//! DE's interface art: sliced buttons that change with hover, press and
//! disabled, and the grey panel frame. It comes from the converted data's
//! `ui` folder; without it the flat colours of the menus stay.

use std::path::Path;

use bevy::image::ImageSampler;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::sprite::{BorderRect, SliceScaleMode, TextureSlicer};
use bevy::ui::{InteractionDisabled, Pressed};

/// What a button looks like right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    Normal,
    Hover,
    Active,
    Disabled,
}

/// The state to show: disabled beats pressed, pressed beats hover.
pub fn button_state(hovered: bool, pressed: bool, disabled: bool) -> ButtonState {
    if disabled {
        ButtonState::Disabled
    } else if pressed {
        ButtonState::Active
    } else if hovered {
        ButtonState::Hover
    } else {
        ButtonState::Normal
    }
}

/// A 3x3 image from nine square RGBA pieces of `size` pixels, row by row
/// from the top left.
pub fn assemble(size: usize, pieces: [&[u8]; 9]) -> Vec<u8> {
    let side = size * 3;
    let mut out = vec![0; side * side * 4];
    for (n, piece) in pieces.iter().enumerate() {
        let (left, top) = ((n % 3) * size, (n / 3) * size);
        for y in 0..size {
            let from = y * size * 4;
            let to = ((top + y) * side + left) * 4;
            out[to..to + size * 4].copy_from_slice(&piece[from..from + size * 4]);
        }
    }
    out
}

/// One button design in its four states.
#[derive(Clone, Debug)]
pub struct ButtonArt {
    normal: Handle<Image>,
    hover: Handle<Image>,
    active: Handle<Image>,
    disabled: Handle<Image>,
    /// Pixels of the frame that keep their size when the button stretches.
    border: f32,
}

impl ButtonArt {
    /// The image for `state`.
    pub fn image(&self, state: ButtonState) -> Handle<Image> {
        match state {
            ButtonState::Normal => &self.normal,
            ButtonState::Hover => &self.hover,
            ButtonState::Active => &self.active,
            ButtonState::Disabled => &self.disabled,
        }
        .clone()
    }

    /// A button node showing `state`, sliced so it stretches to any size.
    pub fn node(&self, state: ButtonState) -> ImageNode {
        ImageNode::new(self.image(state)).with_mode(NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::all(self.border),
            center_scale_mode: SliceScaleMode::Stretch,
            sides_scale_mode: SliceScaleMode::Stretch,
            max_corner_scale: 1.0,
        }))
    }
}

/// The interface art loaded from the converted data.
#[derive(Resource, Clone, Debug)]
pub struct Skin {
    /// DE's red and gold button.
    pub button: ButtonArt,
    /// The grey frame of dialogs and panels, sliced like a button.
    pub panel: Handle<Image>,
    /// The stone strip of the top bar, which repeats along it.
    pub top_bar: Handle<Image>,
    /// Icons of food, wood, gold and stone.
    pub resources: [Handle<Image>; 4],
    /// The black frame around an icon button, in its states.
    pub icon_button: ButtonArt,
    /// The converted unit, building and technology icons.
    pub icons: std::path::PathBuf,
}

/// Pixels of an `npanel` piece.
const PANEL_PIECE: usize = 22;

impl Skin {
    /// Loads the skin from `dir`, the converted data's `ui` folder; `None`
    /// when it is not there.
    pub fn load(dir: &Path, images: &mut Assets<Image>) -> Option<Skin> {
        let buttons = dir.join("menu/buttons");
        let mut state = |name: &str| {
            crate::sprites::load_png(&buttons.join(format!("button_small_{name}.png")))
                .map(|image| images.add(image))
        };
        let button = ButtonArt {
            normal: state("normal")?,
            hover: state("hover")?,
            active: state("active")?,
            // Not every design has a disabled look: it keeps the normal one.
            disabled: state("disabled").or_else(|| state("normal"))?,
            border: 16.0,
        };
        let panels = dir.join("ingame/panels");
        let pieces: Vec<Vec<u8>> = ["tl", "tc", "tr", "cl", "c", "cr", "bl", "bc", "br"]
            .iter()
            .map(|n| {
                let image = crate::sprites::load_png(&panels.join(format!("npanel_{n}_4k.png")))?;
                image
                    .data
                    .filter(|d| d.len() == PANEL_PIECE * PANEL_PIECE * 4)
            })
            .collect::<Option<_>>()?;
        let refs: [&[u8]; 9] = std::array::from_fn(|i| pieces[i].as_slice());
        let side = PANEL_PIECE as u32 * 3;
        let mut panel = Image::new(
            bevy::render::render_resource::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            assemble(PANEL_PIECE, refs),
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        );
        panel.sampler = ImageSampler::nearest();
        let mut picture = |path: std::path::PathBuf| {
            crate::sprites::load_png(&path).map(|image| images.add(image))
        };
        let top_bar = picture(panels.join("top-bar_tile.png"))?;
        let icons = dir.join("ingame/staticons");
        let resources = [
            picture(icons.join("food.png"))?,
            picture(icons.join("wood.png"))?,
            picture(icons.join("gold.png"))?,
            picture(icons.join("stone.png"))?,
        ];
        let mut frame = |file: &str| picture(panels.join(file));
        let icon_button = ButtonArt {
            normal: frame("blank_icon.png")?,
            hover: frame("blank_icon_hover.png")?,
            active: frame("blank_icon_clicked.png")?,
            disabled: frame("blank_icon.png")?,
            border: 12.0,
        };
        Some(Skin {
            button,
            panel: images.add(panel),
            top_bar,
            resources,
            icon_button,
            icons: dir.join("icons"),
        })
    }
}

impl Skin {
    /// A panel frame node: the grey frame, sliced.
    pub fn panel_node(&self) -> ImageNode {
        ImageNode::new(self.panel.clone()).with_mode(NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::all(PANEL_PIECE as f32),
            center_scale_mode: SliceScaleMode::Stretch,
            sides_scale_mode: SliceScaleMode::Stretch,
            max_corner_scale: 1.0,
        }))
    }
}

/// The skin of converted `content`, if it has interface art. It must exist
/// before the first screen is built, so the app loads it as it is set up.
pub fn for_content(content: &crate::content::Content, images: &mut Assets<Image>) -> Option<Skin> {
    match &content.origin {
        crate::content::Origin::Converted(dir) => Skin::load(&dir.join("ui"), images),
        crate::content::Origin::Sandbox(_) => None,
    }
}

/// Marks a button drawn with the skin's button art.
#[derive(Component)]
pub struct SkinButton;

/// Marks a button drawn with the skin's icon frame.
#[derive(Component)]
pub struct IconFrame;

/// Shows each icon button in the state it is in.
pub fn skin_icon_frames(
    skin: Option<Res<Skin>>,
    mut buttons: Query<(&Hovered, Has<Pressed>, &mut ImageNode), With<IconFrame>>,
) {
    let Some(skin) = skin else { return };
    for (hovered, pressed, mut node) in &mut buttons {
        let image = skin
            .icon_button
            .image(button_state(hovered.get(), pressed, false));
        if node.image != image {
            node.image = image;
        }
    }
}

/// Icons loaded from disk by what they show, once each.
#[derive(Resource, Default)]
pub struct Icons {
    loaded: std::collections::HashMap<(bool, String), Option<Handle<Image>>>,
}

impl Icons {
    /// The icon of the unit or building `name`, or of the technology `name`.
    pub fn get(
        &mut self,
        skin: &Skin,
        tech: bool,
        name: &str,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.loaded
            .entry((tech, name.to_string()))
            .or_insert_with(|| {
                let folder = if tech { "techs" } else { "units" };
                crate::sprites::load_png(&skin.icons.join(folder).join(format!("{name}.png")))
                    .map(|image| images.add(image))
            })
            .clone()
    }
}

/// What [`skin_buttons`] reads and changes of a skinned button.
type SkinnedButton = (
    &'static Hovered,
    Has<Pressed>,
    Has<InteractionDisabled>,
    &'static mut ImageNode,
);

/// Shows each skinned button in the state it is in. There are few of them,
/// so all are checked each frame: that also catches a button let go.
pub fn skin_buttons(skin: Option<Res<Skin>>, mut buttons: Query<SkinnedButton, With<SkinButton>>) {
    let Some(skin) = skin else { return };
    for (hovered, pressed, disabled, mut node) in &mut buttons {
        let image = skin
            .button
            .image(button_state(hovered.get(), pressed, disabled));
        if node.image != image {
            node.image = image;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ButtonState, assemble, button_state};

    #[test]
    fn a_button_shows_the_strongest_state() {
        assert_eq!(button_state(false, false, false), ButtonState::Normal);
        assert_eq!(button_state(true, false, false), ButtonState::Hover);
        assert_eq!(button_state(true, true, false), ButtonState::Active);
        assert_eq!(button_state(false, true, false), ButtonState::Active);
        assert_eq!(button_state(true, true, true), ButtonState::Disabled);
    }

    #[test]
    fn nine_pieces_make_one_image_in_reading_order() {
        // Pieces of 2x2 pixels, each one colour: 1 to 9.
        let pieces: Vec<Vec<u8>> = (1..=9u8).map(|n| [n; 16].to_vec()).collect();
        let refs: [&[u8]; 9] = std::array::from_fn(|i| pieces[i].as_slice());
        let image = assemble(2, refs);
        assert_eq!(image.len(), 6 * 6 * 4);
        let pixel = |x: usize, y: usize| image[(y * 6 + x) * 4];
        assert_eq!(pixel(0, 0), 1, "top left corner");
        assert_eq!(pixel(3, 0), 2, "top middle");
        assert_eq!(pixel(5, 1), 3, "top right");
        assert_eq!(pixel(1, 2), 4, "middle left");
        assert_eq!(pixel(2, 3), 5, "centre");
        assert_eq!(pixel(5, 5), 9, "bottom right");
    }
}
