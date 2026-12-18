//! Where converted data goes.

use std::path::PathBuf;

/// The folder converted DE2 data goes to on `os` ("linux", "macos",
/// "windows"), from the environment variables `env` gives.
pub fn data_dir(os: &str, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let base = match os {
        "windows" => PathBuf::from(env("APPDATA")?),
        "macos" => PathBuf::from(env("HOME")?).join("Library/Application Support"),
        _ => match env("XDG_DATA_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(env("HOME")?).join(".local/share"),
        },
    };
    Some(base.join("ageofrust").join("de2"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::data_dir;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn data_goes_to_the_system_data_folder() {
        assert_eq!(
            data_dir("linux", env(&[("HOME", "/home/a")])),
            Some(PathBuf::from("/home/a/.local/share/ageofrust/de2"))
        );
        assert_eq!(
            data_dir(
                "linux",
                env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/data")])
            ),
            Some(PathBuf::from("/data/ageofrust/de2"))
        );
        assert_eq!(
            data_dir("macos", env(&[("HOME", "/Users/a")])),
            Some(PathBuf::from(
                "/Users/a/Library/Application Support/ageofrust/de2"
            ))
        );
        assert_eq!(
            data_dir(
                "windows",
                env(&[("APPDATA", "C:\\Users\\a\\AppData\\Roaming")])
            ),
            Some(
                PathBuf::from("C:\\Users\\a\\AppData\\Roaming")
                    .join("ageofrust")
                    .join("de2")
            )
        );
        assert_eq!(data_dir("linux", env(&[])), None);
    }
}
