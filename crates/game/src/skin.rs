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
    /// A design from its four state images; `border` is the unstretched frame.
    pub fn new(
        normal: Handle<Image>,
        hover: Handle<Image>,
        active: Handle<Image>,
        disabled: Handle<Image>,
        border: f32,
    ) -> ButtonArt {
        ButtonArt {
            normal,
            hover,
            active,
            disabled,
            border,
        }
    }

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
    /// Icons of food, wood, gold and stone.
    pub resources: [Handle<Image>; 4],
    /// The black frame around an icon button, in its states.
    pub icon_button: ButtonArt,
    /// The converted unit, building and technology icons.
    pub icons: std::path::PathBuf,
    /// The panel style folder of each civ, by converted civ name.
    pub styles: std::collections::BTreeMap<String, String>,
    /// The folder of the civ styles' panels.
    pub panels: std::path::PathBuf,
    /// The idle villager button.
    pub idle: ButtonArt,
    /// The population icon.
    pub population: Handle<Image>,
    /// The stat icons: hit points, attack, armour, range.
    pub stats: [Handle<Image>; 4],
    /// The minimap's corner buttons: flare, player scores, colour mode and
    /// filter, in that order.
    pub minimap_buttons: [ButtonArt; 4],
    /// The menu panel's buttons: menu, settings, diplomacy, chat, objectives.
    pub menu_buttons: [ButtonArt; 5],
    /// The tech tree button of a civ without a crest of its own.
    pub techtree: ButtonArt,
    /// The folder of the civs' tech tree buttons.
    pub crests: std::path::PathBuf,
    /// The arrow of the button for the next page of the command grid.
    pub next_page: Handle<Image>,
    /// The button to make a control group, a placeholder for now.
    pub control_group_add: ButtonArt,
}

/// The panel style a civ without an entry gets.
const DEFAULT_STYLE: &str = "WEST";

/// The panels of one civ style.
#[derive(Clone, Debug)]
pub struct StyleArt {
    /// The resource panel, the top left of the screen.
    pub resource_panel: Handle<Image>,
    /// The strip that carries the top edge on across the screen.
    pub top_strip: Handle<Image>,
    /// The dark panel of the commands, bottom left.
    pub command_panel: Handle<Image>,
    /// The parchment panel of the selection, next to it.
    pub selection_panel: Handle<Image>,
    /// The frame of the minimap, bottom right.
    pub map_panel: Handle<Image>,
    /// The panel of the menu buttons, top right.
    pub menu_panel: Handle<Image>,
    /// The age shield for each age, in order.
    pub shields: [ButtonArt; 4],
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
        let stat_dir = dir.join("ingame/staticons");
        let mut stat = |file: &str| {
            crate::sprites::load_png(&stat_dir.join(file)).map(|image| images.add(image))
        };
        let stats = [
            stat("hp.png")?,
            stat("damage.png")?,
            stat("armor.png")?,
            stat("range.png")?,
        ];
        let icon_dir = dir.join("ingame/icons");
        let mut icon = |file: String| {
            crate::sprites::load_png(&icon_dir.join(file)).map(|image| images.add(image))
        };
        let idle = ButtonArt::new(
            icon("idle-villager_normal.png".into())?,
            icon("idle-villager_hover.png".into())?,
            icon("idle-villager_active.png".into())?,
            icon("idle-villager_disabled.png".into())?,
            0.0,
        );
        let population = icon("pop.png".into())?;
        let mut art_of = |prefix: &str| {
            let mut state = |s: &str| icon(format!("{prefix}_{s}.png"));
            let normal = state("normal")?;
            Some(ButtonArt::new(
                normal.clone(),
                state("hover")?,
                state("active")?,
                state("disabled").unwrap_or(normal),
                0.0,
            ))
        };
        let minimap_buttons = [
            art_of("minimap_flare")?,
            art_of("minimap_playerstats")?,
            art_of("minimap_mode_color")?,
            art_of("minimap_filter_all")?,
        ];
        let menu_buttons = [
            art_of("menu_menu")?,
            art_of("menu_settings")?,
            art_of("menu_diplomacy")?,
            art_of("menu_chat")?,
            art_of("menu_objectives")?,
        ];
        // The folder of the icons is `ingame/icons`; the arrow is a menu button.
        let next_page = icon("../../menu/buttons/button_right_normal.png".into())?;
        let control_group_add = {
            let mut state = |s: &str| icon(format!("../panels/ctrlgrp_add_{s}.png"));
            let normal = state("normal")?;
            ButtonArt::new(
                normal.clone(),
                state("hover")?,
                state("active")?,
                normal,
                0.0,
            )
        };
        let techtree = {
            let mut state = |s: &str| icon(format!("menu_techtree_{s}.png"));
            let normal = state("normal")?;
            ButtonArt::new(
                normal.clone(),
                state("hover")?,
                state("active")?,
                normal,
                0.0,
            )
        };
        let styles = std::fs::read_to_string(dir.join("civ_styles.ron"))
            .ok()
            .and_then(|text| ron::from_str(&text).ok())
            .unwrap_or_default();
        Some(Skin {
            button,
            panel: images.add(panel),
            resources,
            icon_button,
            icons: dir.join("icons"),
            styles,
            panels: panels.clone(),
            idle,
            population,
            stats,
            minimap_buttons,
            menu_buttons,
            techtree,
            crests: dir.join("crests"),
            next_page,
            control_group_add,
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

/// DE's interface font from the converted data's `ui` folder, if it is there.
pub fn interface_font(ui: &Path) -> Option<Font> {
    let bytes = std::fs::read(ui.join("fonts/centrg_.ttf")).ok()?;
    (!bytes.is_empty()).then(|| Font::from_bytes(bytes))
}

/// Makes DE's font the one all text uses, when the converted data has it.
pub fn install_font(content: &crate::content::Content, fonts: &mut Assets<Font>) {
    let crate::content::Origin::Converted(dir) = &content.origin else {
        return;
    };
    if let Some(font) = interface_font(&dir.join("ui")) {
        // The default font handle is what text uses unless it names another.
        let _ = fonts.insert(AssetId::default(), font);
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

impl Skin {
    /// The panel style of the civ named `civ`.
    pub fn style_of(&self, civ: &str) -> &str {
        self.styles.get(civ).map_or(DEFAULT_STYLE, String::as_str)
    }

    /// Loads the panels of the style `civ` uses.
    pub fn style_art(&self, civ: &str, images: &mut Assets<Image>) -> Option<StyleArt> {
        let style = self.style_of(civ).to_string();
        let dir = self.panels.join(&style);
        let mut load =
            |file: &str| crate::sprites::load_png(&dir.join(file)).map(|image| images.add(image));
        let resource_panel = load("resource-panel.png")?;
        let top_strip = load("topbar.png")?;
        let command_panel = load("command-panel_extended.png")?;
        let selection_panel = load("single-selection-panel.png")?;
        let map_panel = load("map-panel.png")?;
        let menu_panel = load("menu-panel.png")?;
        let shield = |age: crate::de_hud::Age,
                      load: &mut dyn FnMut(&str) -> Option<Handle<Image>>| {
            let mut state = |s: &str| load(&crate::de_hud::shield_file(age, &style, s));
            let normal = state("normal")?;
            Some(ButtonArt::new(
                normal.clone(),
                state("hover")?,
                state("active")?,
                normal,
                0.0,
            ))
        };
        let [a, b, c, e] = crate::de_hud::Age::ALL;
        Some(StyleArt {
            resource_panel,
            top_strip,
            command_panel,
            selection_panel,
            map_panel,
            menu_panel,
            shields: [
                shield(a, &mut load)?,
                shield(b, &mut load)?,
                shield(c, &mut load)?,
                shield(e, &mut load)?,
            ],
        })
    }
}

impl Skin {
    /// The tech tree button of the civ named `civ`: its crest, or the plain
    /// button without one.
    pub fn crest_art(&self, civ: &str, images: &mut Assets<Image>) -> ButtonArt {
        let mut load = |file: String| {
            crate::sprites::load_png(&self.crests.join(file)).map(|image| images.add(image))
        };
        let art = (|| {
            let normal = load(format!("{civ}.png"))?;
            Some(ButtonArt::new(
                normal.clone(),
                load(format!("{civ}_hover.png"))?,
                load(format!("{civ}_pressed.png"))?,
                normal,
                0.0,
            ))
        })();
        art.unwrap_or_else(|| self.techtree.clone())
    }
}

/// A button that is a plain picture in four states.
#[derive(Component, Clone, Debug)]
pub struct ArtButton(pub ButtonArt);

/// What [`art_buttons`] reads and changes of an art button.
type ArtButtonItem = (
    &'static ArtButton,
    &'static Hovered,
    Has<Pressed>,
    Has<InteractionDisabled>,
    &'static mut ImageNode,
);

/// Shows each art button in the state it is in.
pub fn art_buttons(mut buttons: Query<ArtButtonItem>) {
    for (art, hovered, pressed, disabled, mut node) in &mut buttons {
        let image = art.0.image(button_state(hovered.get(), pressed, disabled));
        if node.image != image {
            node.image = image;
        }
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

    #[test]
    fn the_interface_font_comes_from_the_converted_data_when_there_is_one() {
        let dir = std::env::temp_dir().join(format!("oar-font-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("fonts")).unwrap();
        assert!(super::interface_font(&dir).is_none(), "no file, no font");
        std::fs::write(dir.join("fonts/centrg_.ttf"), b"not really a font").unwrap();
        assert!(super::interface_font(&dir).is_some());
        std::fs::write(dir.join("fonts/centrg_.ttf"), b"").unwrap();
        assert!(
            super::interface_font(&dir).is_none(),
            "an empty file is no font"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
