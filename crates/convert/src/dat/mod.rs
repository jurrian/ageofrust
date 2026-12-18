//! The records of `empires2_x2_p1.dat`.

pub mod graphics;
pub mod units;
pub mod world;

/// Inflates the raw-deflate `.dat` file.
pub fn inflate(packed: &[u8]) -> Result<Vec<u8>, String> {
    miniz_oxide::inflate::decompress_to_vec(packed)
        .map_err(|e| format!("the .dat file does not inflate: {e}"))
}

/// Accepts DE2's versions, `VER 8.x`.
pub fn check_version(version: &str) -> Result<(), String> {
    if version.starts_with("VER 8.") {
        Ok(())
    } else {
        Err(format!(
            "unsupported .dat version {version:?}, expected VER 8.x"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{check_version, inflate};

    #[test]
    fn files_are_raw_deflate() {
        let packed = miniz_oxide::deflate::compress_to_vec(b"VER 8.9\0rest", 6);
        assert_eq!(inflate(&packed).unwrap(), b"VER 8.9\0rest");
        assert!(inflate(b"not deflate at all").is_err());
    }

    #[test]
    fn only_de2_versions_are_read() {
        assert_eq!(check_version("VER 8.9"), Ok(()));
        assert_eq!(
            check_version("VER 7.8"),
            Err("unsupported .dat version \"VER 7.8\", expected VER 8.x".into())
        );
    }
}

#[cfg(test)]
pub(crate) mod bytes {
    /// Little-endian bytes built field by field.
    #[derive(Default)]
    pub struct Bytes(pub Vec<u8>);

    impl Bytes {
        pub fn i8(mut self, v: i8) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn i16(mut self, v: i16) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn i32(mut self, v: i32) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn f32(mut self, v: f32) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn zeros(mut self, n: usize) -> Self {
            self.0.extend(std::iter::repeat_n(0, n));
            self
        }
        pub fn string(mut self, s: &str) -> Self {
            self.0.extend(0x0A60u16.to_le_bytes());
            self.0.extend(u16::try_from(s.len()).unwrap().to_le_bytes());
            self.0.extend(s.as_bytes());
            self
        }
    }
}
