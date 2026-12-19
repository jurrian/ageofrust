//! QUIC links between peers.
//!
//! The network runs on its own thread with a `tokio` runtime; the game talks
//! to it only through channels, so it never blocks. A link is one
//! bidirectional stream carrying messages in order, each framed as a 4-byte
//! little-endian length and the encoded message.
//!
//! Traffic is encrypted but not authenticated: the host makes a throwaway
//! certificate per game and clients accept any certificate.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use rustls::DigitallySignedStruct;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::runtime::Runtime;
use tokio::sync::mpsc as async_mpsc;

use crate::message::{Message, NetError, decode, encode};

/// Largest accepted frame; larger ones are malformed.
pub const MAX_FRAME: usize = 1 << 20;

/// Protocol name in the TLS handshake: peers of other programs fail to connect.
const ALPN: &[u8] = b"ageofrust";

/// Name in the host's certificate; clients do not check it.
const SERVER_NAME: &str = "ageofrust";

/// How long connecting may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// A connection to one peer.
#[derive(Debug)]
pub struct Link {
    outgoing: async_mpsc::UnboundedSender<Message>,
    /// Behind a mutex only so links can be shared between threads.
    incoming: Mutex<mpsc::Receiver<Result<Message, NetError>>>,
    /// A client's own network thread and endpoint; a host's links use the
    /// listener's, and stop working when it goes.
    client: Option<(Runtime, quinn::Endpoint)>,
    /// The task writing to the stream.
    writer: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Link {
    fn drop(&mut self) {
        // Ending the outgoing channel makes the writer deliver what is left,
        // then close the connection.
        self.outgoing = async_mpsc::unbounded_channel().0;
        if let Some((runtime, endpoint)) = self.client.take() {
            // A client's runtime ends with its link: wait for the writer and
            // the close, and drop the endpoint inside the runtime.
            let writer = self.writer.take();
            runtime.block_on(async move {
                if let Some(writer) = writer {
                    let _ = tokio::time::timeout(Duration::from_secs(2), writer).await;
                }
                let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.wait_idle()).await;
            });
        }
    }
}

impl Link {
    /// Sends a message; it arrives after every message sent before it.
    pub fn send(&self, message: &Message) -> Result<(), NetError> {
        self.outgoing.send(message.clone()).map_err(|_| closed())
    }

    /// The next received message, if one is waiting.
    pub fn try_recv(&self) -> Option<Result<Message, NetError>> {
        match self.incoming.lock().expect("never poisoned").try_recv() {
            Ok(m) => Some(m),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(closed())),
        }
    }

    /// The next received message, waiting up to `timeout` for one.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<Result<Message, NetError>> {
        match self
            .incoming
            .lock()
            .expect("never poisoned")
            .recv_timeout(timeout)
        {
            Ok(m) => Some(m),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => Some(Err(closed())),
        }
    }
}

/// Accepts links from clients.
#[derive(Debug)]
pub struct Listener {
    /// The network thread of the listener and its links.
    runtime: Runtime,
    endpoint: quinn::Endpoint,
    /// Behind a mutex only so listeners can be shared between threads.
    accepted: Mutex<mpsc::Receiver<Link>>,
}

impl Listener {
    /// Listens on `addr`; port 0 picks a free port.
    pub fn bind(addr: SocketAddr) -> Result<Listener, NetError> {
        let runtime = runtime()?;
        let config = server_config()?;
        let endpoint = {
            let _guard = runtime.enter();
            quinn::Endpoint::server(config, addr).map_err(io)?
        };
        let (accepted_tx, accepted) = mpsc::channel();
        let accepting = endpoint.clone();
        runtime.spawn(async move {
            while let Some(incoming) = accepting.accept().await {
                let accepted_tx = accepted_tx.clone();
                tokio::spawn(async move {
                    // A client that fails its handshake is simply not accepted.
                    let Ok(connection) = incoming.await else {
                        return;
                    };
                    let Ok((send, recv)) = connection.accept_bi().await else {
                        return;
                    };
                    let link = spawn_link(
                        &tokio::runtime::Handle::current(),
                        None,
                        connection,
                        send,
                        recv,
                    );
                    let _ = accepted_tx.send(link);
                });
            }
        });
        Ok(Listener {
            runtime,
            endpoint,
            accepted: Mutex::new(accepted),
        })
    }

    /// The address it listens on.
    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.endpoint.local_addr().map_err(io)
    }

    /// A newly connected client, if one is waiting. A client's link carries
    /// nothing until the client sends its first message.
    pub fn try_accept(&self) -> Option<Link> {
        self.accepted
            .lock()
            .expect("never poisoned")
            .try_recv()
            .ok()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _guard = self.runtime.enter();
        self.endpoint.close(0u32.into(), b"closed");
    }
}

/// Connects to a host, waiting until connected or [`CONNECT_TIMEOUT`] passes.
/// The client speaks first: the host sees the link once a message arrives.
pub fn connect(addr: SocketAddr) -> Result<Link, NetError> {
    connect_within(addr, CONNECT_TIMEOUT)
}

/// [`connect`], giving up after `timeout`.
pub fn connect_within(addr: SocketAddr, timeout: Duration) -> Result<Link, NetError> {
    let runtime = runtime()?;
    let local: SocketAddr = match addr {
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let config = client_config()?;
    // Endpoints and connections live in the runtime, even when connecting fails.
    let (endpoint, connection, send, recv) = runtime.block_on(async {
        let mut endpoint = quinn::Endpoint::client(local).map_err(io)?;
        endpoint.set_default_client_config(config);
        let connecting = endpoint
            .connect(addr, SERVER_NAME)
            .map_err(|e| NetError::Io(e.to_string()))?;
        let connection = tokio::time::timeout(timeout, connecting)
            .await
            .map_err(|_| NetError::Io(format!("no answer from {addr}")))?
            .map_err(|e| NetError::Io(e.to_string()))?;
        let (send, recv) = connection
            .open_bi()
            .await
            .map_err(|e| NetError::Closed(e.to_string()))?;
        Ok::<_, NetError>((endpoint, connection, send, recv))
    })?;
    let handle = runtime.handle().clone();
    Ok(spawn_link(
        &handle,
        Some((runtime, endpoint)),
        connection,
        send,
        recv,
    ))
}

/// Starts the tasks moving one link's messages between the stream and the channels.
fn spawn_link(
    runtime: &tokio::runtime::Handle,
    client: Option<(Runtime, quinn::Endpoint)>,
    connection: quinn::Connection,
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
) -> Link {
    let (outgoing, mut to_send) = async_mpsc::unbounded_channel::<Message>();
    let (received, incoming) = mpsc::channel();
    let writer = runtime.spawn(async move {
        while let Some(message) = to_send.recv().await {
            let bytes = encode(&message).into_bytes();
            let length = u32::try_from(bytes.len()).expect("messages are far below 4 GiB");
            if send.write_all(&length.to_le_bytes()).await.is_err()
                || send.write_all(&bytes).await.is_err()
            {
                return;
            }
        }
        // The link was dropped: deliver the rest, then let the peer know.
        if send.finish().is_ok() {
            let _ = tokio::time::timeout(Duration::from_secs(1), send.stopped()).await;
        }
        connection.close(0u32.into(), b"closed");
    });
    runtime.spawn(async move {
        loop {
            let message = match read_frame(&mut recv).await {
                Ok(frame) => String::from_utf8(frame)
                    .map_err(|e| NetError::Malformed(e.to_string()))
                    .and_then(|text| decode(&text)),
                Err(e) => Err(e),
            };
            let failed = message.is_err();
            if received.send(message).is_err() || failed {
                return;
            }
        }
    });
    Link {
        outgoing,
        incoming: Mutex::new(incoming),
        client,
        writer: Some(writer),
    }
}

/// Reads one frame; a closed stream is [`NetError::Closed`].
pub(crate) async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> Result<Vec<u8>, NetError> {
    let mut length = [0; 4];
    reader
        .read_exact(&mut length)
        .await
        .map_err(|e| NetError::Closed(e.to_string()))?;
    let length = usize::try_from(u32::from_le_bytes(length)).expect("u32 fits usize");
    if length > MAX_FRAME {
        return Err(NetError::Malformed(format!("frame of {length} bytes")));
    }
    let mut frame = vec![0; length];
    reader
        .read_exact(&mut frame)
        .await
        .map_err(|e| NetError::Closed(e.to_string()))?;
    Ok(frame)
}

fn runtime() -> Result<Runtime, NetError> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("network")
        .enable_all()
        .build()
        .map_err(io)
}

/// Keeps idle links open and notices vanished peers within 10 s.
fn transport() -> Arc<quinn::TransportConfig> {
    let mut transport = quinn::TransportConfig::default();
    transport.keep_alive_interval(Some(Duration::from_secs(2)));
    transport.max_idle_timeout(Some(
        Duration::from_secs(10)
            .try_into()
            .expect("10 s is a valid timeout"),
    ));
    Arc::new(transport)
}

fn provider() -> Arc<CryptoProvider> {
    // ring rather than the post-quantum aws-lc-rs: aws-lc-rs needs CMake and
    // NASM to build on Windows, and post-quantum key exchange does not matter
    // for game traffic.
    #[allow(deprecated)]
    Arc::new(rustls::crypto::ring::default_provider())
}

fn server_config() -> Result<quinn::ServerConfig, NetError> {
    let tls = |e: rustls::Error| NetError::Io(e.to_string());
    let certified = rcgen::generate_simple_self_signed(vec![SERVER_NAME.into()])
        .map_err(|e| NetError::Io(e.to_string()))?;
    let key = PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der());
    let mut crypto = rustls::ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls)?
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key.into())
        .map_err(tls)?;
    crypto.alpn_protocols = vec![ALPN.to_vec()];
    let crypto = QuicServerConfig::try_from(crypto).map_err(|e| NetError::Io(e.to_string()))?;
    let mut config = quinn::ServerConfig::with_crypto(Arc::new(crypto));
    config.transport_config(transport());
    Ok(config)
}

fn client_config() -> Result<quinn::ClientConfig, NetError> {
    let provider = provider();
    let mut crypto = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| NetError::Io(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
        .with_no_client_auth();
    crypto.alpn_protocols = vec![ALPN.to_vec()];
    let crypto = QuicClientConfig::try_from(crypto).map_err(|e| NetError::Io(e.to_string()))?;
    let mut config = quinn::ClientConfig::new(Arc::new(crypto));
    config.transport_config(transport());
    Ok(config)
}

/// Accepts any host certificate, still checking the handshake's signatures:
/// hosts use throwaway certificates nobody could verify.
#[derive(Debug)]
struct AnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn closed() -> NetError {
    NetError::Closed("the connection is closed".into())
}

fn io(e: std::io::Error) -> NetError {
    NetError::Io(e.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::{Ipv4Addr, SocketAddr};
    use std::time::Duration;

    use oar_core::Checksum;

    use super::{Link, Listener, MAX_FRAME, connect, connect_within, read_frame};
    use crate::message::{Message, NetError};

    const WAIT: Duration = Duration::from_secs(5);

    pub(crate) fn loopback() -> SocketAddr {
        (Ipv4Addr::LOCALHOST, 0).into()
    }

    fn hello(name: &str) -> Message {
        Message::Hello {
            version: 1,
            data: Checksum(3),
            name: name.into(),
            game_version: "0.1.0".into(),
        }
    }

    /// The host's side of a client that has sent a message.
    fn accept(listener: &Listener) -> Link {
        let start = std::time::Instant::now();
        loop {
            if let Some(link) = listener.try_accept() {
                return link;
            }
            assert!(start.elapsed() < WAIT, "no client accepted");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn recv(link: &Link) -> Result<Message, NetError> {
        link.recv_timeout(WAIT).expect("a message within 5 s")
    }

    #[test]
    fn messages_travel_both_ways() {
        let listener = Listener::bind(loopback()).unwrap();
        let client = connect(listener.local_addr().unwrap()).unwrap();
        client.send(&hello("ana")).unwrap();
        let host = accept(&listener);
        assert_eq!(recv(&host), Ok(hello("ana")));
        host.send(&Message::Pick {
            civ: oar_data::CivId(1),
        })
        .unwrap();
        assert_eq!(
            recv(&client),
            Ok(Message::Pick {
                civ: oar_data::CivId(1)
            })
        );
        assert!(client.try_recv().is_none());
    }

    #[test]
    fn clients_get_separate_links() {
        let listener = Listener::bind(loopback()).unwrap();
        let addr = listener.local_addr().unwrap();
        let (a, b) = (connect(addr).unwrap(), connect(addr).unwrap());
        a.send(&hello("a")).unwrap();
        let host_a = accept(&listener);
        b.send(&hello("b")).unwrap();
        let host_b = accept(&listener);
        assert_eq!(recv(&host_a), Ok(hello("a")));
        assert_eq!(recv(&host_b), Ok(hello("b")));
        host_b
            .send(&Message::Pick {
                civ: oar_data::CivId(1),
            })
            .unwrap();
        assert_eq!(
            recv(&b),
            Ok(Message::Pick {
                civ: oar_data::CivId(1)
            })
        );
        assert!(a.recv_timeout(Duration::from_millis(200)).is_none());
    }

    #[test]
    fn dropped_links_close_the_other_side() {
        let listener = Listener::bind(loopback()).unwrap();
        let client = connect(listener.local_addr().unwrap()).unwrap();
        client.send(&hello("ana")).unwrap();
        let host = accept(&listener);
        assert_eq!(recv(&host), Ok(hello("ana")));
        drop(client);
        assert!(matches!(recv(&host), Err(NetError::Closed(_))));
    }

    #[test]
    fn oversized_frames_are_malformed() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let length = u32::try_from(2 * MAX_FRAME).unwrap().to_le_bytes();
        let result = runtime.block_on(read_frame(&mut &length[..]));
        assert!(matches!(result, Err(NetError::Malformed(_))), "{result:?}");
        let truncated = [5, 0, 0, 0, b'S'];
        let result = runtime.block_on(read_frame(&mut &truncated[..]));
        assert!(matches!(result, Err(NetError::Closed(_))), "{result:?}");
    }

    #[test]
    fn connecting_to_nobody_fails() {
        let silent = std::net::UdpSocket::bind(loopback()).unwrap();
        let addr = silent.local_addr().unwrap();
        drop(silent);
        let start = std::time::Instant::now();
        let result = connect_within(addr, Duration::from_millis(500));
        assert!(matches!(result, Err(NetError::Io(_))), "{result:?}");
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
