//! Random map scripts beside the converted data.

use std::path::Path;

/// The scripts, relative to the game folder.
pub const SCRIPTS_DIR: &str = "resources/_common/drs/gamedata_x2";

/// Copies the scripts, their includes and `random_map.def` into `out`,
/// keeping the `includes/` folder; returns how many files were copied.
pub fn copy_scripts(game: &Path, out: &Path) -> Result<usize, String> {
    let mut copied = 0;
    for dir in ["", "includes"] {
        let from = game.join(SCRIPTS_DIR).join(dir);
        let to = out.join(dir);
        std::fs::create_dir_all(&to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
        let entries =
            std::fs::read_dir(&from).map_err(|e| format!("cannot read {}: {e}", from.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let wanted = path
                .extension()
                .is_some_and(|e| e == "rms" || e == "inc" || e == "def");
            if wanted && path.is_file() {
                std::fs::copy(&path, to.join(entry.file_name()))
                    .map_err(|e| format!("cannot copy {}: {e}", path.display()))?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}
