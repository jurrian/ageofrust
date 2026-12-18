//! Finds an installed copy of the game through Steam's library folders.

use std::path::{Path, PathBuf};

/// The game data file, relative to the game folder.
pub const DAT_PATH: &str = "resources/_common/dat/empires2_x2_p1.dat";

/// The game folder, relative to a Steam library.
const GAME_FOLDER: &str = "steamapps/common/AoE2DE";

/// Where Steam keeps itself, relative to the home folder, per system.
const STEAM_ROOTS: [&str; 5] = [
    ".local/share/Steam",
    ".steam/steam",
    "snap/steam/common/.local/share/Steam",
    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    "Library/Application Support/Steam",
];

/// Steam's usual folder on Windows.
const WINDOWS_STEAM: &str = "C:\\Program Files (x86)\\Steam";

/// The library folders listed in a `libraryfolders.vdf`.
pub fn library_paths(vdf: &str) -> Vec<String> {
    let mut tokens = vdf.split('"').skip(1).step_by(2);
    let mut paths = Vec::new();
    while let Some(token) = tokens.next() {
        if token == "path"
            && let Some(path) = tokens.next()
        {
            paths.push(path.replace("\\\\", "\\"));
        }
    }
    paths
}

/// Finds the game folder in Steam's libraries under `home`, or in Steam's
/// usual folder on Windows.
pub fn find(home: &Path) -> Option<PathBuf> {
    let roots = STEAM_ROOTS
        .iter()
        .map(|r| home.join(r))
        .chain([PathBuf::from(WINDOWS_STEAM)]);
    let mut libraries = Vec::new();
    for root in roots {
        if let Ok(vdf) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            libraries.extend(library_paths(&vdf).into_iter().map(PathBuf::from));
        }
        libraries.push(root);
    }
    libraries
        .into_iter()
        .map(|library| library.join(GAME_FOLDER))
        .find(|game| game.join(DAT_PATH).is_file())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{DAT_PATH, find, library_paths};

    #[test]
    fn library_paths_come_from_the_vdf() {
        let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"/home/a/.local/share/Steam"
		"apps" { "228980" "1" }
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}"#;
        assert_eq!(
            library_paths(vdf),
            vec![
                "/home/a/.local/share/Steam".to_string(),
                "D:\\SteamLibrary".to_string()
            ]
        );
    }

    fn install(library: &Path) {
        let dat = library.join("steamapps/common/AoE2DE").join(DAT_PATH);
        fs::create_dir_all(dat.parent().unwrap()).unwrap();
        fs::write(dat, b"").unwrap();
    }

    #[test]
    fn games_are_found_in_listed_libraries() {
        let dir = std::env::temp_dir().join(format!("oar-find-{}", std::process::id()));
        let root = dir.join("snap/steam/common/.local/share/Steam");
        let library = dir.join("games");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
                library.display()
            ),
        )
        .unwrap();
        assert_eq!(find(&dir), None, "nothing installed yet");
        install(&library);
        assert_eq!(find(&dir), Some(library.join("steamapps/common/AoE2DE")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn games_are_found_in_a_root_without_a_list() {
        let dir = std::env::temp_dir().join(format!("oar-root-{}", std::process::id()));
        let root = dir.join(".local/share/Steam");
        install(&root);
        assert_eq!(find(&dir), Some(root.join("steamapps/common/AoE2DE")));
        fs::remove_dir_all(&dir).unwrap();
    }
}
