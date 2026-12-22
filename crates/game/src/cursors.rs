//! The mouse cursors: The Age of Kings' own, converted from its interface
//! art, shown as the window's cursor by what is under the mouse.

use std::collections::BTreeMap;
use std::path::Path;

use bevy::prelude::*;
use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow};

use crate::input::{Cursor, CursorKind};
use crate::{Game, PointerOverUi};

/// The converted cursor images with their hotspots, by file name.
#[derive(Resource)]
pub struct Cursors(BTreeMap<String, (Handle<Image>, (u16, u16))>);

impl Cursors {
    /// Loads the cursors from `dir`, the converted data's `ui` folder; `None`
    /// when the data has none (the window keeps the system cursor).
    pub fn load(dir: &Path, images: &mut Assets<Image>) -> Option<Cursors> {
        let folder = dir.join("cursors");
        let spots = std::fs::read_to_string(folder.join("hotspots.txt")).ok()?;
        let mut all = BTreeMap::new();
        for line in spots.lines() {
            let mut parts = line.split_whitespace();
            let (Some(name), Some(x), Some(y)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let image = crate::sprites::load_png(&folder.join(format!("{name}.png")))?;
            let spot = (x.parse().ok()?, y.parse().ok()?);
            all.insert(name.to_string(), (images.add(image), spot));
        }
        all.contains_key("pointer").then_some(Cursors(all))
    }

    fn icon(&self, kind: CursorKind) -> Option<CursorIcon> {
        let (handle, hotspot) = self.0.get(kind.file())?;
        Some(
            CustomCursor::Image(CustomCursorImage {
                handle: handle.clone(),
                hotspot: *hotspot,
                ..default()
            })
            .into(),
        )
    }
}

/// The cursor kind last set, and what it was set for.
#[derive(Default)]
pub struct Shown {
    kind: Option<CursorKind>,
    key: Option<(Vec2, u64, usize)>,
}

/// Sets the window's cursor: the pointer over the HUD, while placing and
/// while dragging a box, otherwise what a right click under the mouse does.
/// The decision is remade only when the mouse, the tick or the selection
/// changed.
#[allow(clippy::too_many_arguments)]
pub fn update(
    cursors: Option<Res<Cursors>>,
    game: Res<Game>,
    over_ui: Res<PointerOverUi>,
    buttons: Res<ButtonInput<MouseButton>>,
    cursor: Cursor,
    window: Single<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
    mut shown: Local<Shown>,
) {
    let Some(cursors) = cursors else { return };
    let world = cursor.world();
    let kind = match world {
        Some(pos) if !over_ui.0 && !buttons.pressed(MouseButton::Left) => {
            let key = (pos, game.sim.tick(), game.selected.len());
            if shown.key == Some(key) && shown.kind.is_some() {
                return;
            }
            shown.key = Some(key);
            if game.placing.is_some() {
                CursorKind::Pointer
            } else {
                crate::input::cursor_kind(&game.sim, &game.fog, game.player, &game.selected, pos)
            }
        }
        _ => {
            shown.key = None;
            CursorKind::Pointer
        }
    };
    if shown.kind == Some(kind) {
        return;
    }
    shown.kind = Some(kind);
    if let Some(icon) = cursors.icon(kind) {
        commands.entity(*window).insert(icon);
    }
}
