//! The window shows the icon of the player's own copy of The Age of Kings, so
//! that the toolbar says which game is running. The icon file is read where it
//! lies; it is not copied or built into the game.

use std::path::{Path, PathBuf};

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy::winit::WINIT_WINDOWS;

/// The window's application ID, which a desktop entry of the same name gives
/// an icon (Wayland has no other way).
pub const APP_ID: &str = "ageofrust";

/// The icon on The Age of Kings' disc.
const ICON_FILE: &str = "48256.ICO";

/// The icon of the install the game remembers, if it is a folder that has one.
fn icon_path() -> Option<PathBuf> {
    let root = oar_convert::paths::data_root(std::env::consts::OS, |k| std::env::var(k).ok())?;
    let from_env = std::env::var_os("OAR_AOK_PATH").map(PathBuf::from);
    Some(oar_convert::paths::find_aok(&root, from_env)?.join(ICON_FILE)).filter(|p| p.is_file())
}

/// The desktop entry that names the icon of windows with [`APP_ID`]. Hidden
/// from the app launcher.
fn desktop_entry(exe: &Path, icon: &Path) -> String {
    let exe = exe.display().to_string().replace('"', "\\\"");
    format!(
        "[Desktop Entry]\nType=Application\nName=Age of Rust\nExec=\"{exe}\"\n\
         Icon={}\nStartupWMClass={APP_ID}\nNoDisplay=true\n",
        icon.display()
    )
}

/// On Linux, writes the desktop entry under the user's data folder, unless it
/// is already as it should be.
fn install_desktop_entry(icon: &Path) -> std::io::Result<()> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share")));
    let Some(base) = base else { return Ok(()) };
    let file = base.join(format!("applications/{APP_ID}.desktop"));
    let entry = desktop_entry(&std::env::current_exe()?, icon);
    if std::fs::read_to_string(&file).is_ok_and(|old| old == entry) {
        return Ok(());
    }
    std::fs::create_dir_all(file.parent().expect("has a parent"))?;
    std::fs::write(file, entry)
}

/// Sets the icon once the window exists: through the desktop entry on Linux,
/// and on the window itself where the system takes one (Windows and X11).
pub fn set_icon(
    mut done: Local<bool>,
    primary: Query<Entity, With<PrimaryWindow>>,
    _main_thread: NonSendMarker,
) {
    if *done {
        return;
    }
    let Ok(primary) = primary.single() else {
        return;
    };
    WINIT_WINDOWS.with_borrow(|windows| {
        let Some(window) = windows.get_window(primary) else {
            return;
        };
        *done = true;
        let Some(path) = icon_path() else {
            return;
        };
        if cfg!(target_os = "linux")
            && let Err(e) = install_desktop_entry(&path)
        {
            warn!("cannot write the desktop entry for the icon: {e}");
        }
        let decoded = std::fs::read(&path)
            .ok()
            .and_then(|b| image::load_from_memory_with_format(&b, image::ImageFormat::Ico).ok());
        if let Some(image) = decoded {
            let image = image.into_rgba8();
            let (w, h) = image.dimensions();
            if let Ok(icon) = winit::window::Icon::from_rgba(image.into_raw(), w, h) {
                window.set_window_icon(Some(icon));
            }
        }
    });
}
