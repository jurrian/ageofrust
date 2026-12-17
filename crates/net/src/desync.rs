//! Desync reports: what a peer saw up to the tick its state stopped
//! matching another's, replayable with [`oar_sim::replay::verify`].

use std::path::Path;

use oar_core::Checksum;
use oar_sim::Tick;
use oar_sim::replay::Replay;
use serde::{Deserialize, Serialize};

/// What one peer knew when its state stopped matching another's.
///
/// Verifying each peer's replay shows which one diverged: an honest peer's
/// replay verifies, the diverged peer's fails.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DesyncReport {
    /// The game so far, as this peer simulated it.
    pub replay: Replay,
    /// The checkpoint tick that differed.
    pub tick: Tick,
    /// This peer's checksum for it.
    pub local: Checksum,
    /// The other peer's checksum for it.
    pub remote: Checksum,
}

/// Writes a report as RON.
pub fn write_report(path: &Path, report: &DesyncReport) -> std::io::Result<()> {
    let text = ron::ser::to_string_pretty(report, ron::ser::PrettyConfig::default())
        .expect("reports always serialize");
    std::fs::write(path, text)
}

/// Reads a report written by [`write_report`].
pub fn read_report(path: &Path) -> std::io::Result<DesyncReport> {
    let text = std::fs::read_to_string(path)?;
    ron::from_str(&text).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use oar_sim::replay::{ReplayError, verify};

    use super::{DesyncReport, read_report, write_report};
    use crate::lockstep::tests::{data, peers, round, setup, walk};

    #[test]
    fn reports_show_which_peer_diverged() {
        let mut peers = peers();
        while peers[1].sim.tick() < 25 {
            round(&mut peers).unwrap();
        }
        peers[1].tamper.push(walk(0, 3));
        while round(&mut peers).is_ok() {
            assert!(peers[0].sim.tick() <= 41, "no desync found by tick 41");
        }
        let report = |p: usize| peers[p].lockstep.report(setup(), data().checksum());
        assert_eq!(
            verify(data(), &report(0)),
            Ok(()),
            "the honest peer's replay holds"
        );
        assert!(matches!(
            verify(data(), &report(1)),
            Err(ReplayError::Desync { .. })
        ));
    }

    #[test]
    fn reports_round_trip() {
        let mut peers = peers();
        for _ in 0..30 {
            round(&mut peers).unwrap();
        }
        let report = DesyncReport {
            replay: peers[0].lockstep.report(setup(), data().checksum()),
            tick: 20,
            local: oar_core::Checksum(1),
            remote: oar_core::Checksum(2),
        };
        let dir = std::env::temp_dir().join(format!("oar-desync-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("report.ron");
        write_report(&path, &report).unwrap();
        assert_eq!(read_report(&path).unwrap(), report);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
