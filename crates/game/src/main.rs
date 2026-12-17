//! The game client: draws the simulation with Bevy and turns input into commands.

mod fog;
mod input;
mod minimap;
mod net;
mod sandbox;
mod view;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use oar_core::{Fixed, Phys2};
use oar_data::{GameData, ResourceKind, UnitTypeId};
use oar_net::{ClientLobby, DesyncReport, HostLobby, NetError, write_report};
use oar_sim::{Command, CommandPayload, GameSetup, PlayerId, Sim, TICKS_PER_SECOND, Unit, UnitId};

use crate::fog::{Fog, TileFog};
use crate::net::{Mode, Net, Options};

/// Input delay of network games in ticks (200 ms).
const INPUT_DELAY: u64 = 4;

/// Most ticks simulated in one frame, so a stall cannot snowball.
const MAX_TICKS_PER_FRAME: u32 = 5;

/// Colours of players 0, 1, ….
const PLAYER_COLORS: [Color; 2] = [Color::srgb(0.2, 0.45, 0.95), Color::srgb(0.9, 0.2, 0.2)];

/// Colour of gaia units without a resource.
const GAIA_COLOR: Color = Color::srgb(0.1, 0.35, 0.1);

fn main() -> AppExit {
    let options = match net::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("{e}\n{}", net::USAGE);
            return AppExit::error();
        }
    };
    let data = load_data();
    let setup = sandbox::setup(&data);
    let sim = Sim::new(data.clone(), &setup).expect("sandbox setup is valid");
    let previous = positions(&sim);
    let net = connect(&options, &data, &setup);

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "ageofrust sandbox".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.05, 0.05, 0.08)))
        .insert_resource(ScreenshotPath(options.screenshot.clone()))
        .init_resource::<Stopped>()
        .insert_resource(Game {
            data,
            setup,
            player: sandbox::LOCAL_PLAYER,
            net,
            recenter: true,
            stop_at: options.exit_at,
            fog: Fog::new(sim.map().width(), sim.map().height()),
            fog_tick: None,
            sim,
            previous,
            accumulator: Duration::ZERO,
            pending: Vec::new(),
            selected: BTreeSet::new(),
            placing: None,
            feedback: None,
        })
        .init_resource::<PointerOverUi>()
        .add_systems(Startup, (spawn_world, minimap::spawn).chain())
        .add_systems(
            Update,
            (
                center_camera,
                pointer_over_ui,
                minimap::click,
                input::camera,
                input::hotkeys,
                input::select,
                input::place,
                input::order,
                advance_simulation,
                update_fog,
                draw_fog,
                sync_views,
                draw_units,
                draw_selection,
                draw_health,
                minimap::draw,
                draw_resources,
                exit_at,
            )
                .chain(),
        )
        .run()
}

/// Opens the lobby the options ask for; the game starts at once offline.
fn connect(options: &Options, data: &GameData, setup: &GameSetup) -> Net {
    let opened = match options.mode {
        Mode::Offline => return Net::Offline,
        Mode::Host(port) => {
            let addr = (std::net::Ipv4Addr::UNSPECIFIED, port).into();
            HostLobby::open(
                options.name.clone(),
                data.checksum(),
                setup.clone(),
                INPUT_DELAY,
                addr,
            )
            .map(Net::Hosting)
        }
        Mode::Join(addr) => {
            ClientLobby::join(addr, options.name.clone(), data.checksum()).map(Net::Joining)
        }
    };
    opened.unwrap_or_else(|e| Net::Ended(e.to_string()))
}

/// How long the game lingers after `--exit-at`, so other peers reach the tick too.
const EXIT_LINGER: Duration = Duration::from_secs(5);

/// Where to save a screenshot at the `--exit-at` tick.
#[derive(Resource)]
struct ScreenshotPath(Option<std::path::PathBuf>);

/// When the game reached its `--exit-at` tick.
#[derive(Resource, Default)]
struct Stopped(Option<Duration>);

/// Logs the checksum at the `--exit-at` tick and takes the screenshot asked
/// for, then quits after [`EXIT_LINGER`].
fn exit_at(
    time: Res<Time>,
    game: Res<Game>,
    mut stopped: ResMut<Stopped>,
    screenshot: Res<ScreenshotPath>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if game.stop_at != Some(game.sim.tick()) {
        return;
    }
    let now = time.elapsed();
    let since = *stopped.0.get_or_insert_with(|| {
        info!(
            "stopped at tick {} with checksum {:016x}",
            game.sim.tick(),
            game.sim.checksum().0
        );
        if let Some(path) = &screenshot.0 {
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(path.clone()));
        }
        now
    });
    if now - since >= EXIT_LINGER {
        exit.write(AppExit::Success);
    }
}

/// Centres the camera on the local player's units when the game starts.
fn center_camera(mut game: ResMut<Game>, mut camera: Single<&mut Transform, With<Camera2d>>) {
    if !game.recenter {
        return;
    }
    game.recenter = false;
    if let Some(unit) = game
        .sim
        .units()
        .iter()
        .find(|u| u.owner == Some(game.player))
    {
        camera.translation = view::screen_of(unit.pos).extend(camera.translation.z);
    }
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
    /// The game data.
    data: Arc<GameData>,
    /// How the game started, for desync reports.
    setup: GameSetup,
    /// The local player.
    pub player: PlayerId,
    /// The connection to the other players.
    net: Net,
    /// Whether the camera should move to the local player's units.
    recenter: bool,
    /// The tick the game stops at, if any.
    stop_at: Option<u64>,
    /// What the local player has explored and sees.
    pub fog: Fog,
    /// The tick the fog was computed for.
    fog_tick: Option<u64>,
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

/// Starts the network game once the lobby is done.
fn start_network_game(game: &mut Game) -> Result<(), NetError> {
    match &mut game.net {
        Net::Hosting(lobby) => {
            lobby.poll()?;
            if lobby.full() {
                let Net::Hosting(lobby) = std::mem::replace(&mut game.net, Net::Offline) else {
                    unreachable!()
                };
                game.net = Net::Playing(lobby.start()?);
            }
        }
        Net::Joining(lobby) => {
            if lobby.poll()? {
                let Net::Joining(lobby) = std::mem::replace(&mut game.net, Net::Offline) else {
                    unreachable!()
                };
                let setup = lobby.setup().expect("started lobbies have a setup").clone();
                game.player = lobby.player().expect("started lobbies have a player");
                game.sim = Sim::new(game.data.clone(), &setup)
                    .map_err(|e| NetError::Malformed(format!("the host's setup: {e}")))?;
                game.previous = positions(&game.sim);
                game.fog = Fog::new(game.sim.map().width(), game.sim.map().height());
                game.fog_tick = None;
                game.setup = setup;
                game.recenter = true;
                game.net = Net::Playing(lobby.start());
            }
        }
        Net::Offline | Net::Playing(_) | Net::Ended(_) => {}
    }
    Ok(())
}

/// Simulates one tick of the local game.
fn step(game: &mut Game, commands: &[Command]) {
    step_sim(
        &mut game.sim,
        &mut game.previous,
        &mut game.feedback,
        game.player,
        commands,
    );
}

/// Simulates one tick, keeping positions for interpolation and the reason
/// the simulation refused a local order.
fn step_sim(
    sim: &mut Sim,
    previous: &mut BTreeMap<UnitId, Phys2>,
    feedback: &mut Option<(String, Duration)>,
    player: PlayerId,
    commands: &[Command],
) -> oar_core::Checksum {
    *previous = positions(sim);
    let checksum = sim.step(commands).expect("orders are well-formed");
    if let Some(r) = sim.rejections().iter().find(|r| r.player == player) {
        *feedback = Some((r.reason.to_string(), FEEDBACK_TIME));
    }
    checksum
}

/// Marks a UI node that takes the mouse: clicks on it never reach the world.
#[derive(Component)]
pub struct HudNode;

/// Whether the mouse is over a [`HudNode`].
#[derive(Resource, Default)]
pub struct PointerOverUi(pub bool);

fn pointer_over_ui(
    mut over: ResMut<PointerOverUi>,
    nodes: Query<&bevy::ui::RelativeCursorPosition, With<HudNode>>,
) {
    over.0 = nodes.iter().any(|n| n.cursor_over());
}

/// Recomputes the fog after the simulation moved on.
fn update_fog(mut game: ResMut<Game>) {
    let game = &mut *game;
    if game.fog_tick != Some(game.sim.tick()) {
        game.fog.update(&game.sim, game.player);
        game.fog_tick = Some(game.sim.tick());
    }
}

/// A map tile and its terrain index.
#[derive(Component)]
struct TileView(oar_core::Tile, usize);

/// Per terrain, its materials when visible, explored and unexplored.
#[derive(Resource)]
struct TerrainMaterials(Vec<[Handle<ColorMaterial>; 3]>);

/// Gives every tile the material of its fog state when the fog changed.
fn draw_fog(
    game: Res<Game>,
    materials: Res<TerrainMaterials>,
    mut drawn: Local<Option<u64>>,
    mut tiles: Query<(&TileView, &mut MeshMaterial2d<ColorMaterial>)>,
) {
    if *drawn == Some(game.fog.generation()) {
        return;
    }
    *drawn = Some(game.fog.generation());
    for (tile, mut material) in &mut tiles {
        let state = match game.fog.tile(tile.0) {
            TileFog::Visible => 0,
            TileFog::Explored => 1,
            TileFog::Unexplored => 2,
        };
        let handle = &materials.0[tile.1][state];
        if material.0 != *handle {
            material.0 = handle.clone();
        }
    }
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

pub(crate) fn unit_color(sim: &Sim, unit: &Unit) -> Color {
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
    commands.spawn((Camera2d, Transform::default()));

    let diamond = meshes.add(Rhombus::new(view::TILE_W, view::TILE_H));
    let unexplored = materials.add(Color::srgb(0.02, 0.02, 0.03));
    let terrain_materials: Vec<[Handle<ColorMaterial>; 3]> = sim
        .data()
        .terrains
        .iter()
        .map(|t| {
            let color = Color::srgb_u8(t.color[0], t.color[1], t.color[2]);
            let dimmed = color.to_srgba() * 0.45;
            [
                materials.add(color),
                materials.add(Color::Srgba(dimmed.with_alpha(1.0))),
                unexplored.clone(),
            ]
        })
        .collect();
    for se in 0..i32::from(map.height()) {
        for ne in 0..i32::from(map.width()) {
            let tile = oar_core::Tile::new(ne, se);
            let terrain = map.get(tile).expect("tile on map");
            commands.spawn((
                TileView(tile, usize::from(terrain.0)),
                Mesh2d(diamond.clone()),
                MeshMaterial2d(terrain_materials[usize::from(terrain.0)][2].clone()),
                Transform::from_translation(view::screen_of(tile.center()).extend(0.0)),
            ));
        }
    }
    commands.insert_resource(TerrainMaterials(terrain_materials));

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

/// Runs as many fixed ticks as real time demands, applying pending orders on
/// the first; in a network game, only ticks every player's input arrived for.
fn advance_simulation(time: Res<Time>, mut game: ResMut<Game>) {
    game.accumulator += time.delta();
    if let Err(e) = start_network_game(&mut game) {
        game.net = Net::Ended(e.to_string());
    }
    let game = &mut *game;
    let tick = Duration::from_secs(1) / TICKS_PER_SECOND;
    let mut steps = 0;
    if game.stop_at == Some(game.sim.tick()) {
        return;
    }
    match &mut game.net {
        Net::Offline => {
            while game.accumulator >= tick
                && steps < MAX_TICKS_PER_FRAME
                && game.stop_at != Some(game.sim.tick())
            {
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
                step(game, &commands);
                game.accumulator -= tick;
                steps += 1;
            }
        }
        Net::Playing(session) => {
            for payload in game.pending.drain(..) {
                session.queue(payload);
            }
            let result = (|| {
                session.pump(game.sim.tick())?;
                while game.accumulator >= tick
                    && steps < MAX_TICKS_PER_FRAME
                    && game.stop_at != Some(game.sim.tick())
                {
                    let at = game.sim.tick();
                    let Some(commands) = session.ready(at) else {
                        // Waiting for another player: do not catch up in a burst later.
                        game.accumulator = game.accumulator.min(tick);
                        break;
                    };
                    let checksum = step_sim(
                        &mut game.sim,
                        &mut game.previous,
                        &mut game.feedback,
                        game.player,
                        &commands,
                    );
                    session.advance(at, checksum)?;
                    session.pump(game.sim.tick())?;
                    game.accumulator -= tick;
                    steps += 1;
                }
                Ok::<(), NetError>(())
            })();
            if let Err(e) = result {
                let mut message = e.to_string();
                if let NetError::Desync {
                    tick,
                    local,
                    remote,
                    ..
                } = e
                {
                    let report = DesyncReport {
                        replay: session.report(game.setup.clone(), game.data.checksum()),
                        tick,
                        local,
                        remote,
                    };
                    let path = std::path::PathBuf::from(format!("desync-{tick}.ron"));
                    message += &match write_report(&path, &report) {
                        Ok(()) => format!("; report written to {}", path.display()),
                        Err(e) => format!("; writing the report failed: {e}"),
                    };
                }
                game.net = Net::Ended(message);
            }
        }
        Net::Hosting(_) | Net::Joining(_) | Net::Ended(_) => game.accumulator = Duration::ZERO,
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
    mut views: Query<(Entity, &UnitView, &mut Transform, &mut Visibility)>,
) {
    let tick = Duration::from_secs(1) / TICKS_PER_SECOND;
    let alpha = (game.accumulator.as_secs_f32() / tick.as_secs_f32()).min(1.0);
    for (entity, view, mut transform, mut visibility) in &mut views {
        let Some(unit) = game.sim.unit(view.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let shown = if game.fog.shows(&game.sim, game.player, unit) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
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
        if !game.fog.shows(&game.sim, game.player, unit) {
            continue;
        }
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
        if unit.hp >= t.hp || !game.fog.shows(&game.sim, game.player, unit) {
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
    let [food, wood, gold, stone] = game.sim.stockpile(game.player);
    let carrying: Fixed = game
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(game.player))
        .filter_map(|u| u.carrying.map(|(_, a)| a))
        .fold(Fixed::ZERO, |sum, a| sum + a);
    let (used, space) = game.sim.population(game.player);
    let mut text = format!(
        "Food {food}   Wood {wood}   Gold {gold}   Stone {stone}   Pop {used}/{space}      (carried {})\n\
         H house, B barracks, T town centre, R archery range (villagers); V villager, M militia, E archer (buildings)",
        carrying.raw() >> Fixed::FRAC_BITS
    );
    let age = match game.sim.data().tech_id("feudal_age") {
        Some(feudal) if game.sim.has_researched(game.player, feudal) => "Feudal Age",
        _ => "Dark Age",
    };
    let civ = &game.sim.data().civ(game.sim.civ(game.player)).name;
    text += &format!("\n{civ}, {age}");
    let options = input::research_options(&game.sim, game.player, &game.selected);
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
    let others = (0..game.setup.players)
        .map(PlayerId)
        .filter(|&p| p != game.player);
    if game.sim.is_defeated(game.player) {
        text += "\nDefeat";
    } else if others.into_iter().all(|p| game.sim.is_defeated(p)) {
        text += "\nVictory";
    }
    match &game.net {
        Net::Offline | Net::Playing(_) => {}
        Net::Hosting(lobby) => {
            let port = lobby.local_addr().map_or(0, |a| a.port());
            text += &format!(
                "\nHosting on UDP port {port}: {} of {} players ({})",
                lobby.names().len(),
                game.setup.players,
                lobby.names().join(", ")
            );
        }
        Net::Joining(lobby) => match lobby.player() {
            Some(p) => {
                text += &format!(
                    "\nJoined as player {}, waiting for the host to start",
                    p.0 + 1
                )
            }
            None => text += "\nConnecting to the host",
        },
        Net::Ended(e) => text += &format!("\nGame over: {e}"),
    }
    if let Some((reason, _)) = &game.feedback {
        text += &format!("\n{reason}");
    }
    bar.0 = text;
}
