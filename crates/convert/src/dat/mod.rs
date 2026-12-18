//! The records of `empires2_x2_p1.dat`.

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
