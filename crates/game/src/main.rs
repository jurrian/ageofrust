//! The game client: draws the simulation with Bevy and turns input into commands.

mod input;
mod sandbox;
mod view;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use oar_core::Phys2;
use oar_data::GameData;
use oar_sim::{Command, CommandPayload, Sim, TICKS_PER_SECOND, UnitId};

/// Most ticks simulated in one frame, so a stall cannot snowball.
const MAX_TICKS_PER_FRAME: u32 = 5;

/// Colours of players 0, 1, ….
const PLAYER_COLORS: [Color; 2] = [Color::srgb(0.2, 0.45, 0.95), Color::srgb(0.9, 0.2, 0.2)];

fn main() -> AppExit {
    let data = load_data();
    let sim = Sim::new(data.clone(), &sandbox::setup(&data)).expect("sandbox setup is valid");
    let positions = sim.units().iter().map(|u| u.pos).collect();

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "openage_rust sandbox".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.05, 0.05, 0.08)))
        .insert_resource(Game {
            sim,
            previous: positions,
            accumulator: Duration::ZERO,
            pending: Vec::new(),
            selected: BTreeSet::new(),
        })
        .add_systems(Startup, spawn_world)
        .add_systems(
            Update,
            (
                input::camera,
                input::select,
                input::order_move,
                advance_simulation,
                draw_units,
                draw_selection,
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
    previous: Vec<Phys2>,
    /// Real time not yet simulated.
    accumulator: Duration,
    /// Orders waiting for the next tick.
    pub pending: Vec<CommandPayload>,
    /// The local player's selected units.
    pub selected: BTreeSet<UnitId>,
}

/// Draws a unit of the simulation.
#[derive(Component)]
struct UnitView(UnitId);

fn spawn_world(
    mut commands: Commands,
    game: Res<Game>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let map = game.sim.map();
    let data = game.sim.data();
    commands.spawn((
        Camera2d,
        Transform::from_translation(view::phys_to_screen(24.0, 24.0).extend(0.0)),
    ));

    let diamond = meshes.add(Rhombus::new(view::TILE_W, view::TILE_H));
    let terrain_materials: Vec<_> = data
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

    let player_materials: Vec<_> = PLAYER_COLORS.iter().map(|&c| materials.add(c)).collect();
    let gaia_material = materials.add(Color::srgb(0.1, 0.35, 0.1));
    for unit in game.sim.units() {
        let radius = data.unit_type(unit.unit_type).radius.to_f32();
        let shape = meshes.add(Ellipse::new(
            radius * view::TILE_W / 2.0,
            radius * view::TILE_H / 2.0,
        ));
        commands.spawn((
            UnitView(unit.id),
            Mesh2d(shape),
            MeshMaterial2d(match unit.owner {
                Some(p) => player_materials[usize::from(p.0)].clone(),
                None => gaia_material.clone(),
            }),
            Transform::default(),
        ));
    }
}

/// Runs as many fixed ticks as real time demands, applying pending orders on the first.
fn advance_simulation(time: Res<Time>, mut game: ResMut<Game>) {
    let tick = Duration::from_secs(1) / TICKS_PER_SECOND;
    game.accumulator += time.delta();
    let mut steps = 0;
    while game.accumulator >= tick && steps < MAX_TICKS_PER_FRAME {
        game.previous = game.sim.units().iter().map(|u| u.pos).collect();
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
        game.sim.step(&commands).expect("local orders are valid");
        game.accumulator -= tick;
        steps += 1;
    }
    if steps == MAX_TICKS_PER_FRAME {
        game.accumulator = Duration::ZERO;
    }
}

/// Places unit views between their previous and current positions.
fn draw_units(game: Res<Game>, mut views: Query<(&UnitView, &mut Transform)>) {
    let tick = Duration::from_secs(1) / TICKS_PER_SECOND;
    let alpha = game.accumulator.as_secs_f32() / tick.as_secs_f32();
    for (view, mut transform) in &mut views {
        let index = game
            .sim
            .units()
            .binary_search_by_key(&view.0, |u| u.id)
            .expect("unit exists");
        let from = view::screen_of(game.previous[index]);
        let to = view::screen_of(game.sim.units()[index].pos);
        let p = from.lerp(to, alpha.min(1.0));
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
        let unit = game.sim.unit(view.0).expect("unit exists");
        let radius = game.sim.data().unit_type(unit.unit_type).radius.to_f32() * 1.4;
        let half = Vec2::new(radius * view::TILE_W / 2.0, radius * view::TILE_H / 2.0);
        gizmos.ellipse_2d(
            Isometry2d::from_translation(transform.translation.truncate()),
            half,
            Color::WHITE,
        );
    }
}
