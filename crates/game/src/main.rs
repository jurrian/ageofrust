//! The game client: draws the simulation with Bevy and turns input into commands.

mod input;
mod sandbox;
mod view;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use oar_core::{Fixed, Phys2};
use oar_data::{GameData, ResourceKind, UnitTypeId};
use oar_sim::{Command, CommandPayload, Sim, TICKS_PER_SECOND, Unit, UnitId};

/// Most ticks simulated in one frame, so a stall cannot snowball.
const MAX_TICKS_PER_FRAME: u32 = 5;

/// Colours of players 0, 1, ….
const PLAYER_COLORS: [Color; 2] = [Color::srgb(0.2, 0.45, 0.95), Color::srgb(0.9, 0.2, 0.2)];

/// Colour of gaia units without a resource.
const GAIA_COLOR: Color = Color::srgb(0.1, 0.35, 0.1);

fn main() -> AppExit {
    let data = load_data();
    let sim = Sim::new(data.clone(), &sandbox::setup(&data)).expect("sandbox setup is valid");
    let previous = positions(&sim);

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "ageofrust sandbox".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.05, 0.05, 0.08)))
        .insert_resource(Game {
            sim,
            previous,
            accumulator: Duration::ZERO,
            pending: Vec::new(),
            selected: BTreeSet::new(),
            placing: None,
            feedback: None,
        })
        .add_systems(Startup, spawn_world)
        .add_systems(
            Update,
            (
                input::camera,
                input::hotkeys,
                input::select,
                input::place,
                input::order,
                advance_simulation,
                sync_views,
                draw_units,
                draw_selection,
                draw_health,
                draw_resources,
            )
                .chain(),
        )
        .run()
}

/// Loads the sandbox data from the workspace's `assets/`.
fn load_data() -> Arc<GameData> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/sandbox.ron");
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    Arc::new(GameData::from_ron(&text).unwrap_or_else(|e| panic!("{path}: {e}")))
}

/// The simulation and what the client keeps around it.
#[derive(Resource)]
pub struct Game {
    /// The simulation.
    pub sim: Sim,
    /// Unit positions before the last tick, for interpolated drawing.
    previous: BTreeMap<UnitId, Phys2>,
    /// Real time not yet simulated.
    accumulator: Duration,
    /// Orders waiting for the next tick.
    pub pending: Vec<CommandPayload>,
    /// The local player's selected units.
    pub selected: BTreeSet<UnitId>,
    /// The building type being placed, if any.
    pub placing: Option<UnitTypeId>,
    /// The latest refusal of a local order, and the real time it is still shown.
    feedback: Option<(String, Duration)>,
}

/// How long the reason for a refused order stays on screen.
const FEEDBACK_TIME: Duration = Duration::from_secs(3);

fn positions(sim: &Sim) -> BTreeMap<UnitId, Phys2> {
    sim.units().iter().map(|u| (u.id, u.pos)).collect()
}

/// Draws a unit of the simulation; remembers whether it was drawn complete.
#[derive(Component)]
struct UnitView(UnitId, bool);

/// The local player's stockpile display.
#[derive(Component)]
struct ResourceBar;

/// Offset from a unit's position (the centre of its anchor tile) to the centre of its footprint.
fn footprint_offset(sim: &Sim, unit: &Unit) -> Vec2 {
    let size = sim.type_of(unit).footprint.map_or(1.0, f32::from);
    let half = (size - 1.0) / 2.0;
    view::phys_to_screen(half, half)
}

fn unit_color(sim: &Sim, unit: &Unit) -> Color {
    let kind = sim.type_of(unit).supply.map(|s| s.kind);
    match (kind, unit.owner) {
        (Some(ResourceKind::Food), _) => Color::srgb(0.8, 0.2, 0.6),
        (Some(ResourceKind::Wood), _) => Color::srgb(0.05, 0.3, 0.08),
        (Some(ResourceKind::Gold), _) => Color::srgb(0.95, 0.8, 0.1),
        (Some(ResourceKind::Stone), _) => Color::srgb(0.6, 0.6, 0.6),
        (None, Some(p)) if unit.is_complete() => PLAYER_COLORS[usize::from(p.0)],
        (None, Some(p)) => PLAYER_COLORS[usize::from(p.0)].with_alpha(0.35),
        (None, None) => GAIA_COLOR,
    }
}

fn spawn_world(
    mut commands: Commands,
    game: Res<Game>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let sim = &game.sim;
    let map = sim.map();
    commands.spawn((
        Camera2d,
        Transform::from_translation(view::phys_to_screen(12.0, 12.0).extend(0.0)),
    ));

    let diamond = meshes.add(Rhombus::new(view::TILE_W, view::TILE_H));
    let terrain_materials: Vec<_> = sim
        .data()
        .terrains
        .iter()
        .map(|t| materials.add(Color::srgb_u8(t.color[0], t.color[1], t.color[2])))
        .collect();
    for se in 0..i32::from(map.height()) {
        for ne in 0..i32::from(map.width()) {
            let tile = oar_core::Tile::new(ne, se);
            let terrain = map.get(tile).expect("tile on map");
            commands.spawn((
                Mesh2d(diamond.clone()),
                MeshMaterial2d(terrain_materials[usize::from(terrain.0)].clone()),
                Transform::from_translation(view::screen_of(tile.center()).extend(0.0)),
            ));
        }
    }

    commands.spawn((
        ResourceBar,
        Text::new(""),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(12.0),
            ..default()
        },
    ));
}

/// Runs as many fixed ticks as real time demands, applying pending orders on the first.
fn advance_simulation(time: Res<Time>, mut game: ResMut<Game>) {
    let tick = Duration::from_secs(1) / TICKS_PER_SECOND;
    game.accumulator += time.delta();
    let mut steps = 0;
    while game.accumulator >= tick && steps < MAX_TICKS_PER_FRAME {
        game.previous = positions(&game.sim);
        let at = game.sim.tick();
        let commands: Vec<Command> = game
            .pending
            .drain(..)
            .map(|payload| Command {
                tick: at,
                player: sandbox::LOCAL_PLAYER,
                payload,
            })
            .collect();
        game.sim
            .step(&commands)
            .expect("local orders are well-formed");
        if let Some(r) = game
            .sim
            .rejections()
            .iter()
            .find(|r| r.player == sandbox::LOCAL_PLAYER)
        {
            game.feedback = Some((r.reason.to_string(), FEEDBACK_TIME));
        }
        game.accumulator -= tick;
        steps += 1;
    }
    if steps == MAX_TICKS_PER_FRAME {
        game.accumulator = Duration::ZERO;
    }
    if let Some((_, left)) = &mut game.feedback {
        *left = left.saturating_sub(time.delta());
        if left.is_zero() {
            game.feedback = None;
        }
    }
}

/// Spawns views for units without one and redraws foundations once they are complete.
fn sync_views(
    mut commands: Commands,
    game: Res<Game>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut views: Query<(&mut UnitView, &mut MeshMaterial2d<ColorMaterial>)>,
) {
    let sim = &game.sim;
    let mut drawn = BTreeSet::new();
    for (mut view, mut material) in &mut views {
        drawn.insert(view.0);
        if let Some(unit) = sim.unit(view.0)
            && unit.is_complete() != view.1
        {
            view.1 = unit.is_complete();
            material.0 = materials.add(unit_color(sim, unit));
        }
    }
    for unit in sim.units().iter().filter(|u| !drawn.contains(&u.id)) {
        let unit_type = sim.type_of(unit);
        let shape = match unit_type.footprint {
            Some(size) => {
                // Slightly smaller than the footprint, so neighbouring trees stay distinguishable.
                let size = f32::from(size) * 0.8;
                meshes.add(Rhombus::new(size * view::TILE_W, size * view::TILE_H))
            }
            None => {
                let radius = unit_type.radius.to_f32();
                meshes.add(Ellipse::new(
                    radius * view::TILE_W / 2.0,
                    radius * view::TILE_H / 2.0,
                ))
            }
        };
        commands.spawn((
            UnitView(unit.id, unit.is_complete()),
            Mesh2d(shape),
            MeshMaterial2d(materials.add(unit_color(sim, unit))),
            Transform::from_translation(Vec3::new(0.0, 0.0, -10.0)),
        ));
    }
}

/// Places unit views between their previous and current positions; removes views of removed units.
fn draw_units(
    mut commands: Commands,
    game: Res<Game>,
    mut views: Query<(Entity, &UnitView, &mut Transform)>,
) {
    let tick = Duration::from_secs(1) / TICKS_PER_SECOND;
    let alpha = (game.accumulator.as_secs_f32() / tick.as_secs_f32()).min(1.0);
    for (entity, view, mut transform) in &mut views {
        let Some(unit) = game.sim.unit(view.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let from = view::screen_of(game.previous.get(&unit.id).copied().unwrap_or(unit.pos));
        let to = view::screen_of(unit.pos);
        let p = from.lerp(to, alpha) + footprint_offset(&game.sim, unit);
        // Lower on screen is closer to the viewer.
        transform.translation = p.extend(1.0 - p.y * 1e-5);
    }
}

/// Rings around selected units.
fn draw_selection(game: Res<Game>, views: Query<(&UnitView, &Transform)>, mut gizmos: Gizmos) {
    for (view, transform) in &views {
        if !game.selected.contains(&view.0) {
            continue;
        }
        let Some(unit) = game.sim.unit(view.0) else {
            continue;
        };
        let radius = game.sim.type_of(unit).radius.to_f32() * 1.4;
        let half = Vec2::new(radius * view::TILE_W / 2.0, radius * view::TILE_H / 2.0);
        gizmos.ellipse_2d(
            Isometry2d::from_translation(transform.translation.truncate()),
            half,
            Color::WHITE,
        );
    }
}

/// Health bars above damaged units.
fn draw_health(game: Res<Game>, views: Query<(&UnitView, &Transform)>, mut gizmos: Gizmos) {
    for (view, transform) in &views {
        let Some(unit) = game.sim.unit(view.0) else {
            continue;
        };
        let t = game.sim.type_of(unit);
        if unit.hp >= t.hp {
            continue;
        }
        let width = (t.radius.to_f32() * 2.0).max(0.5) * view::TILE_W / 2.0;
        let left = transform.translation.truncate()
            + Vec2::new(-width / 2.0, t.radius.to_f32() * view::TILE_H + 8.0);
        let health = width * unit.hp as f32 / t.hp as f32;
        gizmos.line_2d(
            left,
            left + Vec2::new(width, 0.0),
            Color::srgb(0.6, 0.1, 0.1),
        );
        gizmos.line_2d(
            left,
            left + Vec2::new(health, 0.0),
            Color::srgb(0.2, 0.9, 0.2),
        );
    }
}

/// Shows the local player's stockpile.
fn draw_resources(game: Res<Game>, mut bar: Single<&mut Text, With<ResourceBar>>) {
    let [food, wood, gold, stone] = game.sim.stockpile(sandbox::LOCAL_PLAYER);
    let carrying: Fixed = game
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(sandbox::LOCAL_PLAYER))
        .filter_map(|u| u.carrying.map(|(_, a)| a))
        .fold(Fixed::ZERO, |sum, a| sum + a);
    let (used, space) = game.sim.population(sandbox::LOCAL_PLAYER);
    let mut text = format!(
        "Food {food}   Wood {wood}   Gold {gold}   Stone {stone}   Pop {used}/{space}      (carried {})\n\
         H house, B barracks, T town centre, R archery range (villagers); V villager, M militia, E archer (buildings)",
        carrying.raw() >> Fixed::FRAC_BITS
    );
    let age = match game.sim.data().tech_id("feudal_age") {
        Some(feudal) if game.sim.has_researched(sandbox::LOCAL_PLAYER, feudal) => "Feudal Age",
        _ => "Dark Age",
    };
    let civ = &game
        .sim
        .data()
        .civ(game.sim.civ(sandbox::LOCAL_PLAYER))
        .name;
    text += &format!("\n{civ}, {age}");
    let options = input::research_options(&game.sim, sandbox::LOCAL_PLAYER, &game.selected);
    for (n, (_, tech)) in options.iter().enumerate().take(9) {
        let t = game.sim.data().tech(*tech);
        let cost: Vec<String> = ["food", "wood", "gold", "stone"]
            .iter()
            .zip(t.cost.as_array())
            .filter(|(_, c)| *c > 0)
            .map(|(name, c)| format!("{c} {name}"))
            .collect();
        text += &format!("\n{}: research {} ({})", n + 1, t.name, cost.join(", "));
    }
    if let Some(name) = game.placing.map(|t| &game.sim.data().unit_type(t).name) {
        text += &format!("\nPlacing {name}: left click to build, right click or Esc to cancel");
    }
    if game.sim.is_defeated(sandbox::LOCAL_PLAYER) {
        text += "\nDefeat";
    } else if game.sim.is_defeated(oar_sim::PlayerId(1)) {
        text += "\nVictory";
    }
    if let Some((reason, _)) = &game.feedback {
        text += &format!("\n{reason}");
    }
    bar.0 = text;
}
