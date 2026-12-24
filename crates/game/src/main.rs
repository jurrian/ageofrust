//! The game client: draws the simulation with Bevy and turns input into commands.

mod action_ui;
mod aok_hud;
mod arrows;
mod audio;
mod bench;
mod bindings;
mod chat;
mod content;
mod cursors;
mod de_hud;
mod enemies;
mod first_run;
mod fog;
mod fps;
mod gather_flag;
mod groups;
mod hud;
mod icon;
mod input;
mod lobby;
mod menu;
mod minimap;
mod net;
mod opus_audio;
mod sandbox;
mod saves;
mod settings;
mod skin;
mod sprites;
mod start;
mod terrain;
mod version;
mod view;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use oar_core::{Phys2, Tile};
use oar_data::{GameData, ResourceKind, TerrainId, UnitTypeId};
use oar_net::{ClientLobby, DesyncReport, HostLobby, NetError, write_report};
use oar_sim::{
    AttackAnimation, Command, CommandPayload, GameSetup, PlayerId, Sim, Task, Unit, UnitId,
};

use crate::fog::Fog;
use crate::net::{Mode, Net};

/// Input delay of network games in ticks (200 ms).
const INPUT_DELAY: u64 = 4;

/// Most ticks simulated in one frame, so a stall cannot snowball.
const MAX_TICKS_PER_FRAME: u32 = 5;

/// Colours of players 0, 1, ….
const PLAYER_COLORS: [Color; 8] = [
    Color::srgb(0.2, 0.45, 0.95),
    Color::srgb(0.9, 0.2, 0.2),
    Color::srgb(0.15, 0.7, 0.15),
    Color::srgb(0.9, 0.85, 0.1),
    Color::srgb(0.1, 0.8, 0.8),
    Color::srgb(0.7, 0.2, 0.8),
    Color::srgb(0.6, 0.6, 0.6),
    Color::srgb(1.0, 0.55, 0.0),
];

/// Colour of gaia units without a resource.
const GAIA_COLOR: Color = Color::srgb(0.1, 0.35, 0.1);

fn main() -> AppExit {
    if std::env::args().skip(1).any(|a| a == "--version") {
        println!("oar-game {}", version::full());
        return AppExit::Success;
    }
    let options = match net::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("{e}\n{}", net::USAGE);
            return AppExit::error();
        }
    };

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: version::window_title(),
            name: Some(icon::APP_ID.into()),
            // Benchmarks measure the target resolution.
            resolution: if options.bench.is_some() {
                bevy::window::WindowResolution::new(1920, 1080)
            } else {
                default()
            },
            ..default()
        }),
        ..default()
    }))
    .add_systems(Update, icon::set_icon)
    .insert_resource(ClearColor(Color::srgb(0.05, 0.05, 0.08)))
    .insert_resource(ScreenshotPath(options.screenshot.clone()))
    .init_resource::<Stopped>()
    .init_resource::<groups::ControlGroups>()
    .init_resource::<PointerOverUi>()
    .insert_resource(Launch {
        mode: options.mode.clone().unwrap_or(Mode::Offline),
        name: options.name.clone(),
    })
    .init_resource::<sprites::SheetCache>()
    .add_systems(Startup, spawn_camera)
    .add_systems(
        Update,
        (
            present_by_focus,
            skin::skin_buttons,
            skin::art_buttons,
            de_hud::track_ui_scale,
        ),
    );
    fps::add(&mut app);
    if std::env::var_os("OAR_FPS").is_some() {
        // Also logs frames per second and frame time every second.
        app.add_plugins(bevy::diagnostic::LogDiagnosticsPlugin::default());
    }
    // Without a copy of The Age of Kings to convert, the first start asks for one.
    let first_run = options.mode.is_none()
        && options.bench.is_none()
        && options.content == net::Content::Default
        && content::needs_aok(options.ruleset);
    let initial = if first_run {
        AppState::FirstRun
    } else if options.mode.is_some() {
        AppState::Playing
    } else {
        AppState::Menu
    };
    add_lifecycle(&mut app, initial, options.exit_at);
    audio::add_playback(&mut app);
    let settings_file = settings::settings_path();
    let mut volumes = settings_file
        .as_deref()
        .map(settings::load)
        .unwrap_or_default()
        .volumes;
    if options.mute {
        volumes.master = 0;
    }
    let wasd_pan = bindings::WasdPan(
        settings_file
            .as_deref()
            .map(settings::load)
            .unwrap_or_default()
            .wasd_pan,
    );
    app.insert_resource(volumes)
        .insert_resource(wasd_pan)
        .insert_resource(settings::SettingsFile(
            settings_file.filter(|_| !options.mute),
        ));
    // The default data folder is made current first: converted again from
    // the game install when it is old, or the sandbox with a warning when
    // there is no install to convert.
    let outdated = (options.content == net::Content::Default && !first_run)
        .then(|| content::prepare_default(options.ruleset))
        .flatten();
    if first_run {
        first_run::add(&mut app, options.ruleset);
    }
    let content = match outdated {
        Some(warning) => content::sandbox(Some(warning)),
        None => content::load(&options.content, options.ruleset),
    };
    bindings::warn_of_collisions(content.hotkeys.as_deref(), wasd_pan);
    match content.notice() {
        Some(notice) => {
            info!("{notice}");
            app.insert_resource(menu::MenuStatus(notice));
        }
        None => info!("playing converted data from {:?}", content.origin),
    }
    let content_data = content.data.clone();
    if let Some(civ) = &options.civ
        && content.data.civ_id(civ).is_none()
    {
        eprintln!("{}", content::unknown_civ(&content.data, civ));
        return AppExit::error();
    }
    if let Some((name, _)) = &options.enemy
        && content.data.unit_type_id(name).is_none()
    {
        eprintln!("unknown unit {name:?} for --enemy");
        return AppExit::error();
    }
    app.insert_resource(CivChoice(options.civ.clone()))
        .insert_resource(EnemyChoice(options.enemy.clone()));
    skin::install_font(
        &content,
        &mut app.world_mut().resource_mut::<Assets<Font>>(),
    );
    let skin = skin::for_content(
        &content,
        &mut app.world_mut().resource_mut::<Assets<Image>>(),
    );
    if let Some(skin) = skin {
        app.insert_resource(skin);
    }
    if let content::Origin::Converted(dir) = &content.origin
        && let Some(cursors) = cursors::Cursors::load(
            &dir.join("ui"),
            &mut app.world_mut().resource_mut::<Assets<Image>>(),
        )
    {
        app.insert_resource(cursors);
    }
    app.insert_resource(content)
        .insert_resource(MapChoice {
            name: options.map.clone(),
            seed: options.seed,
        })
        .insert_resource(AiChoice(options.ai));
    if let Err(message) = saves::add(&mut app, &options, &content_data) {
        eprintln!("error: {message}");
        return AppExit::error();
    }
    if let Some(out) = options.bench.clone() {
        app.insert_resource(bench::BenchRun::new(out)).add_systems(
            Update,
            bench::run
                .run_if(in_state(AppState::Playing))
                .run_if(resource_exists::<Game>),
        );
    }
    app.add_systems(Update, screenshot_menu.run_if(in_state(AppState::Menu)));
    add_game_systems(&mut app);
    app.run()
}

/// The systems that play a game; they run only in [`AppState::Playing`].
fn add_game_systems(app: &mut App) {
    app.add_systems(
        PreUpdate,
        chat::keys
            .after(bevy::input::InputSystems)
            .run_if(in_state(AppState::Playing)),
    );
    app.add_systems(
        Update,
        (
            chat::receive,
            // The lobby polls the connection here; nothing else of the
            // game runs until the match starts.
            advance_simulation,
            (
                center_camera,
                view::track_viewport,
                pointer_over_ui,
                minimap::click,
                minimap::order,
                (
                    input::camera,
                    input::hotkeys,
                    groups::keys,
                    input::select,
                    input::place,
                    input::order,
                )
                    .chain()
                    .run_if(|game: Option<Res<Game>>| game.is_some_and(|g| !g.menu_open)),
                (input::keep_view_on_map, cursors::update).chain(),
                update_fog,
                draw_fog,
                (sync_views, draw_foundations).chain(),
                (arrows::draw, gather_flag::draw).chain(),
                draw_units,
                animate_sprites,
                animate_corpses,
                draw_selection,
                draw_health,
                minimap::draw,
                hud::draw,
                (
                    de_hud::update_top_bar,
                    de_hud::update_selection,
                    de_hud::update_queue,
                    de_hud::show_tooltip,
                )
                    .chain(),
                exit_at,
            )
                .chain()
                .run_if(|game: Option<Res<Game>>| game.is_some_and(|g| !g.in_lobby())),
        )
            .chain()
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(Update, lobby::show.run_if(in_state(AppState::Playing)))
    // Runs in the menus too, to free the pointer again.
    .add_systems(Update, (input::confine_cursor, input::toggle_fullscreen))
    .add_systems(
        Update,
        aok_hud::fit_camera.run_if(in_state(AppState::Playing)),
    );
}

/// Whether the player is in the menus or in a game.
#[derive(States, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum AppState {
    /// The first start, asking for The Age of Kings.
    FirstRun,
    /// The start screen.
    #[default]
    Menu,
    /// A game, alone or over the network.
    Playing,
}

/// How the next game starts.
#[derive(Resource, Clone, Debug)]
pub struct Launch {
    /// Alone, hosting or joining.
    pub mode: Mode,
    /// The local player's name.
    pub name: String,
}

/// Whether the computer plays the other players in single player.
#[derive(Resource, Clone, Copy, Debug)]
struct AiChoice(bool);

impl Default for AiChoice {
    fn default() -> Self {
        AiChoice(true)
    }
}

/// Which random map script and seed games use.
#[derive(Resource, Clone, Debug, Default)]
struct MapChoice {
    name: String,
    seed: Option<u64>,
}

/// The enemies to place next to the local town centre, from `--enemy`.
#[derive(Resource, Clone, Debug, Default)]
struct EnemyChoice(Option<(String, usize)>);

/// The civilisation the local player plays, from `--civ`.
#[derive(Resource, Clone, Debug, Default)]
struct CivChoice(Option<String>);

/// The tick games stop at, from `--exit-at`.
#[derive(Resource)]
struct StopAt(Option<u64>);

/// Adds the app states, and creating and removing games on entering and
/// leaving [`AppState::Playing`].
fn add_lifecycle(app: &mut App, initial: AppState, stop_at: Option<u64>) {
    app.insert_resource(content::sandbox(None))
        .init_resource::<MapChoice>()
        .init_resource::<view::Viewport>()
        .init_resource::<AiChoice>()
        .init_resource::<CivChoice>()
        .init_resource::<lobby::Notice>()
        .init_resource::<EnemyChoice>()
        .insert_resource(StopAt(stop_at))
        .insert_state(initial)
        .add_systems(
            OnEnter(AppState::Playing),
            (start_game, spawn_world, minimap::spawn, hud::spawn).chain(),
        )
        .add_systems(OnExit(AppState::Playing), (end_game, aok_hud::leave));
    menu::add(app);
    action_ui::add(app);
    app.add_observer(de_hud::on_panel_button);
    app.add_observer(de_hud::on_queue_click);
    audio::add(app);
}

/// Creates the game the [`Launch`] asks for. A connection that fails at
/// once returns to the start screen, unless the run is scripted with
/// `--exit-at`.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
fn start_game(
    mut commands: Commands,
    content: Res<content::Content>,
    launch: Res<Launch>,
    stop_at: Res<StopAt>,
    map_choice: Res<MapChoice>,
    ai: Res<AiChoice>,
    bench: Option<Res<bench::BenchRun>>,
    civ: Res<CivChoice>,
    enemy: Res<EnemyChoice>,
    mut next: ResMut<NextState<AppState>>,
    pending: Option<ResMut<saves::PendingLoad>>,
) {
    if let Some(mut game) = pending.and_then(|mut p| p.take_game()) {
        // A saved game that is hosted waits for the other players to join it.
        if let Mode::Host(port) = launch.mode {
            host_saved(&mut game, &launch, port);
        }
        commands.insert_resource(game);
        return;
    }
    let data = content.data.clone();
    let seed = map_choice.seed.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64)
    });
    let script = bench.is_some();
    let mut setup = if script {
        oar_bench::battle(&data, oar_bench::Size::FULL)
    } else {
        content.setup(&map_choice.name, seed)
    };
    // `--civ` picks the local player's civilisation in a single player game.
    if let (Some(civ), Mode::Offline) = (&civ.0, &launch.mode) {
        content::choose_civ(&mut setup, &data, civ, sandbox::LOCAL_PLAYER)
            .expect("checked at startup");
    }
    // Each player starts with their civilisation's scout.
    content::civ_start_units(&mut setup, &data);
    // `--enemy` puts units of player 2 next to the local town centre.
    if let (Some((name, count)), Mode::Offline) = (&enemy.0, &launch.mode) {
        enemies::add_enemies(
            &mut setup,
            &data,
            name,
            *count,
            sandbox::LOCAL_PLAYER,
            PlayerId(1),
        )
        .unwrap_or_else(|e| warn!("--enemy: {e}"));
    }
    let players = setup.players;
    let sim = Sim::new(data.clone(), &setup).expect("sandbox setup is valid");
    let mut net = connect(&launch, &data, &setup);
    // The map the host starts with, when there is a choice.
    if let Net::Hosting(lobby) = &mut net {
        let maps = content.maps();
        if let Some(map) = maps
            .iter()
            .find(|m| **m == map_choice.name)
            .or(maps.first())
        {
            lobby.set_map(map.clone());
        }
    }
    if matches!(net, Net::Ended(_)) && stop_at.0.is_none() {
        next.set(AppState::Menu);
    }
    commands.insert_resource(Game {
        data,
        setup,
        player: sandbox::LOCAL_PLAYER,
        net,
        recenter: true,
        stop_at: stop_at.0,
        fog: {
            let mut fog = Fog::new(sim.map().width(), sim.map().height());
            if script {
                // Every unit drawn: the worst case.
                fog.reveal_all();
            }
            fog
        },
        fog_tick: None,
        previous: positions(&sim),
        sim,
        accumulator: Duration::ZERO,
        pending: Vec::new(),
        selected: BTreeSet::new(),
        inspected: None,
        placing: None,
        placing_line: None,
        action_page: 0,
        build_menu: None,
        focus: None,
        focus_after: None,
        feedback: None,
        menu_open: false,
        chat: chat::Chat::default(),
        script,
        ai: if launch.mode == Mode::Offline && ai.0 && !script {
            (0..players)
                .map(PlayerId)
                .filter(|&p| p != sandbox::LOCAL_PLAYER)
                .collect()
        } else {
            Vec::new()
        },
    });
}

/// Removes the game; its entities go with the state. Dropping it closes
/// any network connection.
fn end_game(mut commands: Commands, game: Res<Game>, mut status: ResMut<menu::MenuStatus>) {
    if let Net::Ended(reason) = &game.net {
        status.0.clone_from(reason);
    }
    commands.remove_resource::<Game>();
    commands.remove_resource::<minimap::MinimapImage>();
}

/// Waits for vsync only while the window has focus. A hidden window under
/// vsync can stall each frame for a second, which would slow the game and,
/// in lockstep, every other player; unfocused, winit caps updates at 60 Hz.
fn present_by_focus(mut windows: Query<&mut Window>, bench: Option<Res<bench::BenchRun>>) {
    for mut window in &mut windows {
        // A benchmark measures frames as fast as they come.
        let mode = if window.focused && bench.is_none() {
            bevy::window::PresentMode::AutoVsync
        } else {
            bevy::window::PresentMode::AutoNoVsync
        };
        if window.present_mode != mode {
            window.present_mode = mode;
        }
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((Camera2d, Transform::default()));
}

/// Makes a loaded game one that others join: the host plays player 0, every
/// other player of the save is a place for a joining player, and each of
/// them gets the saved state when they join. The computer players of the save
/// stay out: those places are for people.
fn host_saved(game: &mut Game, launch: &Launch, port: u16) {
    let addr = (std::net::Ipv4Addr::UNSPECIFIED, port).into();
    // The computer's places are taken by people, who get no computer's gifts.
    game.sim.forget_computers();
    let state = ron::ser::to_string(&game.sim.to_save());
    let opened = state
        .map_err(|e| NetError::Malformed(format!("the saved state: {e}")))
        .and_then(|state| {
            HostLobby::open_saved(
                launch.name.clone(),
                version::full(),
                game.data.checksum(),
                game.setup.clone(),
                INPUT_DELAY,
                addr,
                oar_net::Saved {
                    tick: game.sim.tick(),
                    state: &state,
                },
            )
        });
    game.net = opened.map_or_else(|e| Net::Ended(e.to_string()), Net::Hosting);
    // The host sees the game as its first player does.
    if game.player != sandbox::LOCAL_PLAYER {
        game.player = sandbox::LOCAL_PLAYER;
        game.fog = Fog::new(game.sim.map().width(), game.sim.map().height());
        game.fog_tick = None;
    }
    game.ai.clear();
    game.selected.clear();
    game.menu_open = false;
}

/// Opens the lobby the launch asks for; the game starts at once offline.
fn connect(launch: &Launch, data: &GameData, setup: &GameSetup) -> Net {
    let opened = match launch.mode {
        Mode::Offline => return Net::Offline,
        Mode::Host(port) => {
            let addr = (std::net::Ipv4Addr::UNSPECIFIED, port).into();
            HostLobby::open(
                launch.name.clone(),
                version::full(),
                data.checksum(),
                setup.clone(),
                INPUT_DELAY,
                addr,
            )
            .map(Net::Hosting)
        }
        Mode::Join(addr) => {
            ClientLobby::join(addr, launch.name.clone(), version::full(), data.checksum())
                .map(Net::Joining)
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
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
fn exit_at(
    time: Res<Time>,
    game: Res<Game>,
    mut stopped: ResMut<Stopped>,
    screenshot: Res<ScreenshotPath>,
    mut save: ResMut<saves::SaveAtExit>,
    cameras: Query<(&Transform, &Projection), With<Camera2d>>,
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
        let camera = cameras
            .iter()
            .next()
            .map_or([0.0, 0.0, 1.0], |(t, p)| saves::camera_of(t, p));
        save.write(&game, camera);
        if let Some(path) = &screenshot.0 {
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(path.clone()));
        }
        now
    });
    if now - since >= EXIT_LINGER {
        exit.write(if save.failed {
            AppExit::error()
        } else {
            AppExit::Success
        });
    }
}

/// Saves the start screen to the `--screenshot` path after a second, then quits.
fn screenshot_menu(
    time: Res<Time>,
    screenshot: Res<ScreenshotPath>,
    mut stopped: ResMut<Stopped>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = &screenshot.0 else { return };
    let now = time.elapsed();
    if now < Duration::from_secs(1) {
        return;
    }
    let since = *stopped.0.get_or_insert_with(|| {
        commands
            .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
            .observe(bevy::render::view::screenshot::save_to_disk(path.clone()));
        now
    });
    if now - since >= Duration::from_secs(1) {
        exit.write(AppExit::Success);
    }
}

/// Centres the camera on the local player's units when the game starts.
fn center_camera(mut game: ResMut<Game>, mut camera: Single<&mut Transform, With<Camera2d>>) {
    if let Some(id) = game.focus.take()
        && let Some(unit) = game.sim.unit(id)
    {
        camera.translation = view::screen_of(unit.pos).extend(camera.translation.z);
    }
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

/// The simulation and what the client keeps around it.
#[derive(Resource)]
pub struct Game {
    /// The game data.
    data: Arc<GameData>,
    /// How the game started, for desync reports.
    pub(crate) setup: GameSetup,
    /// The local player.
    pub player: PlayerId,
    /// The connection to the other players.
    pub(crate) net: Net,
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
    /// Something the player clicked that is not theirs to command, such as
    /// an enemy or a resource: only its figures are shown.
    pub inspected: Option<UnitId>,
    /// The building type being placed, if any.
    pub placing: Option<UnitTypeId>,
    /// The ends of the wall being dragged out while placing one.
    pub placing_line: Option<(Tile, Tile)>,
    /// Which page of the action buttons is shown, when there are several.
    pub action_page: usize,
    /// The builder's menu of buildings that is open, if any.
    pub build_menu: Option<input::BuildMenu>,
    /// A unit the camera should move to, once.
    pub focus: Option<UnitId>,
    /// The building the camera last jumped to with a `GOTO_` key.
    pub focus_after: Option<UnitId>,
    /// The latest refusal of a local order, and the real time it is still shown.
    pub(crate) feedback: Option<(String, Duration)>,
    /// Whether the in-game menu is open.
    pub menu_open: bool,
    /// The chat line, the chat shown and whether cheats are on.
    pub(crate) chat: chat::Chat,
    /// Players the computer plays, in single player.
    ai: Vec<PlayerId>,
    /// Whether every player follows the benchmark battle's script.
    script: bool,
}

impl Game {
    /// What the selection panel describes: the selected units, or else the
    /// thing the player looked at.
    pub fn described(&self) -> BTreeSet<UnitId> {
        if self.selected.is_empty() {
            self.inspected.into_iter().collect()
        } else {
            self.selected.clone()
        }
    }

    /// Whether the players still wait in the network lobby: no game is
    /// shown, heard or simulated until it starts.
    pub fn in_lobby(&self) -> bool {
        matches!(self.net, Net::Hosting(_) | Net::Joining(_))
    }

    /// Whether the simulation waits: a single-player game with its menu open.
    pub fn paused(&self) -> bool {
        self.menu_open && matches!(self.net, Net::Offline)
    }

    /// Whether the match is decided and the game stands still for good. A
    /// scripted run (`--exit-at`) goes on to its tick.
    pub fn over(&self) -> bool {
        self.stop_at.is_none() && self.sim.is_over()
    }
}

/// How long the reason for a refused order stays on screen.
const FEEDBACK_TIME: Duration = Duration::from_secs(3);

fn positions(sim: &Sim) -> BTreeMap<UnitId, Phys2> {
    sim.units().iter().map(|u| (u.id, u.pos)).collect()
}

/// Starts the network game once the lobby is done.
fn start_network_game(game: &mut Game, content: &content::Content) -> Result<(), NetError> {
    match &mut game.net {
        Net::Hosting(lobby) => {
            lobby.poll()?;
            // The host starts the game from the lobby; a scripted run
            // (`--exit-at`) has nobody to press the button.
            if lobby.full() && game.stop_at.is_some() {
                lobby::start_hosted(game, content).map_err(NetError::Malformed)?;
            }
        }
        Net::Joining(lobby) => {
            if lobby.poll()? {
                let Net::Joining(lobby) = std::mem::replace(&mut game.net, Net::Offline) else {
                    unreachable!()
                };
                // What the host started with: its map, players and civilisations.
                let setup = lobby.setup().expect("started lobbies have a setup");
                game.player = lobby.player().expect("started lobbies have a player");
                game.sim = match lobby.snapshot() {
                    // A saved game: the state the host sent, at its tick.
                    Some(text) => {
                        let saved: oar_sim::save::SimSave = ron::from_str(&text)
                            .map_err(|e| NetError::Malformed(format!("the saved state: {e}")))?;
                        let sim = Sim::from_save(game.data.clone(), &saved)
                            .map_err(|e| NetError::Malformed(format!("the saved state: {e}")))?;
                        if sim.tick() != lobby.tick() {
                            return Err(NetError::Malformed(
                                "the saved state is of another tick than the host said".into(),
                            ));
                        }
                        sim
                    }
                    None => Sim::new(game.data.clone(), &setup)
                        .map_err(|e| NetError::Malformed(format!("the host's setup: {e}")))?,
                };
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

/// Gives terrain chunks the colours of their tiles' fog when the fog changed.
fn draw_fog(
    game: Res<Game>,
    mut drawn: Local<Option<u64>>,
    mut chunks: Query<&mut terrain::TerrainChunk>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if *drawn == Some(game.fog.generation()) {
        return;
    }
    *drawn = Some(game.fog.generation());
    for mut chunk in &mut chunks {
        chunk.show(&game.fog, &mut meshes);
    }
}

/// Draws a unit of the simulation; remembers whether it was drawn complete.
#[derive(Component)]
struct UnitView(UnitId, bool);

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
        (None, Some(p)) if unit.is_complete() => {
            PLAYER_COLORS[usize::from(p.0) % PLAYER_COLORS.len()]
        }
        (None, Some(p)) => PLAYER_COLORS[usize::from(p.0) % PLAYER_COLORS.len()].with_alpha(0.35),
        (None, None) => GAIA_COLOR,
    }
}

fn spawn_world(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<content::Content>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let sim = &game.sim;
    let map = sim.map();
    let terrain_dir = match &content.origin {
        content::Origin::Converted(dir) => Some(dir.join("terrain")),
        content::Origin::Sandbox(_) => None,
    };
    // How many tiles each texture covers, where the converter says.
    let repeats: std::collections::BTreeMap<String, i32> = terrain_dir
        .as_ref()
        .and_then(|dir| std::fs::read_to_string(dir.join("textures.ron")).ok())
        .and_then(|text| ron::from_str(&text).ok())
        .unwrap_or_default();
    let repeat_of: Vec<i32> = sim
        .data()
        .terrains
        .iter()
        .map(|t| {
            t.texture
                .as_ref()
                .and_then(|name| repeats.get(name).copied())
                .unwrap_or(terrain::TEXTURE_TILES)
        })
        .collect();
    let terrain_materials: Vec<Handle<ColorMaterial>> = sim
        .data()
        .terrains
        .iter()
        .map(|t| {
            let texture = terrain_dir
                .as_ref()
                .zip(t.texture.as_ref())
                .and_then(|(dir, name)| sprites::load_texture(&dir.join(format!("{name}.png"))))
                .map(|image| images.add(image));
            // Fog dims through the vertex colours.
            let color = match &texture {
                Some(_) => Color::WHITE,
                None => Color::srgb_u8(t.color[0], t.color[1], t.color[2]),
            };
            materials.add(ColorMaterial {
                color,
                texture,
                ..default()
            })
        })
        .collect();
    commands.insert_resource(TerrainLooks {
        materials: terrain_materials.clone(),
        repeats: repeat_of.clone(),
    });
    for chunk in terrain::chunks(map) {
        let repeat = repeat_of
            .get(chunk.terrain)
            .copied()
            .unwrap_or(terrain::TEXTURE_TILES);
        let (material, bundle) =
            terrain::TerrainChunk::spawn(chunk, repeat, &game.fog, &mut meshes);
        commands.spawn((
            bundle,
            MeshMaterial2d(terrain_materials[material].clone()),
            DespawnOnExit(AppState::Playing),
        ));
    }
}

/// Each terrain's material and how many tiles its texture covers, for the
/// foundations drawn under buildings.
#[derive(Resource)]
struct TerrainLooks {
    materials: Vec<Handle<ColorMaterial>>,
    repeats: Vec<i32>,
}

/// The foundation terrain drawn under a building's tiles (a farm is only
/// this), until the building is gone or takes another.
#[derive(Component)]
struct Foundation(UnitId, TerrainId, Option<fog::Site>);

/// The terrain under `unit`: its type's foundation, but for a farm still
/// being built, which The Age of Kings lays as bare soil in three stages,
/// one for each third of the work (`0052e420`: terrain 29 + the third).
fn foundation_terrain(sim: &Sim, unit: &oar_sim::Unit) -> Option<TerrainId> {
    let unit_type = sim.type_of(unit);
    let built = unit_type.foundation.as_deref()?;
    let stage = unit.construction.and_then(|done| {
        let needed = unit_type.create_time.filter(|_| unit_type.name == "farm")?;
        let third = (done.to_f32() * 3.0 / needed.to_f32()) as u8;
        sim.data()
            .terrain_id(&format!("farm_cnst{}", third.min(2) + 1))
    });
    stage.or_else(|| sim.data().terrain_id(built))
}

/// Spawns the foundation of a building that has none, and removes those of
/// buildings that are gone; each shows where the fog shows its building.
fn draw_foundations(
    mut commands: Commands,
    game: Res<Game>,
    looks: Option<Res<TerrainLooks>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut drawn: Query<(Entity, &Foundation, &mut Visibility)>,
) {
    let Some(looks) = looks else { return };
    let sim = &game.sim;
    let mut have = BTreeSet::new();
    for (entity, foundation, mut visibility) in &mut drawn {
        // Out of sight, a foundation stays as it was last seen.
        let remembered = foundation.2.is_some_and(|s| !game.fog.sees_site(s));
        match sim
            .unit(foundation.0)
            .filter(|u| remembered || foundation_terrain(sim, u) == Some(foundation.1))
        {
            Some(unit) => {
                have.insert(foundation.0);
                let shown = if game.fog.shows(sim, game.player, unit) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                visibility.set_if_neq(shown);
            }
            // Gone out of sight: it stays until the player looks again.
            None if remembered && *visibility != Visibility::Hidden => {}
            None => commands.entity(entity).despawn(),
        }
    }
    for unit in sim.units().iter().filter(|u| !have.contains(&u.id)) {
        let unit_type = sim.type_of(unit);
        let (Some(size), Some(terrain)) = (unit_type.footprint, foundation_terrain(sim, unit))
        else {
            continue;
        };
        let t = usize::from(terrain.0);
        let Some(material) = looks.materials.get(t) else {
            continue;
        };
        let tiles: Vec<oar_core::Tile> =
            oar_sim::grid::footprint_tiles(unit.pos.tile(), size).collect();
        let repeat = looks
            .repeats
            .get(t)
            .copied()
            .unwrap_or(terrain::TEXTURE_TILES);
        // A terrain chunk, so that it dims with the ground around it.
        let (_, (chunk, mesh, mut place)) = terrain::TerrainChunk::spawn(
            terrain::ChunkTiles { terrain: t, tiles },
            repeat,
            &game.fog,
            &mut meshes,
        );
        // Above the ground, below every unit.
        place.translation.z = 0.5;
        commands.spawn((
            Foundation(unit.id, terrain, game.fog.site(sim, game.player, unit)),
            chunk,
            mesh,
            MeshMaterial2d(material.clone()),
            place,
            // Shown at once, so a farm does not blink between its stages.
            if game.fog.shows(sim, game.player, unit) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
            DespawnOnExit(AppState::Playing),
        ));
    }
}

/// Runs as many fixed ticks as real time demands, applying pending orders on
/// the first; in a network game, only ticks every player's input arrived for.
fn advance_simulation(
    time: Res<Time>,
    mut game: ResMut<Game>,
    content: Res<content::Content>,
    difficulty: Option<Res<menu::ChosenDifficulty>>,
) {
    if game.paused() {
        game.accumulator = Duration::ZERO;
        return;
    }
    game.accumulator += time.delta();
    if let Err(e) = start_network_game(&mut game, &content) {
        game.net = Net::Ended(e.to_string());
    }
    let game = &mut *game;
    let tick = content::tick_duration(&game.data);
    let mut steps = 0;
    if game.stop_at == Some(game.sim.tick()) {
        return;
    }
    let scripted = game.stop_at.is_some();
    match &mut game.net {
        Net::Offline => {
            while game.accumulator >= tick
                && steps < MAX_TICKS_PER_FRAME
                && game.stop_at != Some(game.sim.tick())
                && !game.over()
            {
                let at = game.sim.tick();
                let mut commands: Vec<Command> = game
                    .pending
                    .drain(..)
                    .map(|payload| Command {
                        tick: at,
                        player: sandbox::LOCAL_PLAYER,
                        payload,
                    })
                    .collect();
                // The first tick tells the simulation what the computer
                // players' level is, so saves and replays keep it.
                if at == 0 {
                    let difficulty = difficulty.as_deref().map(|d| d.0).unwrap_or_default();
                    commands.extend(game.ai.iter().map(|&player| Command {
                        tick: at,
                        player,
                        payload: CommandPayload::SetComputer { difficulty },
                    }));
                }
                if game.script {
                    commands.extend(oar_bench::script(&game.sim, at, oar_bench::FIGHT_AT));
                }
                for &player in &game.ai {
                    if oar_ai::thinks_at(player, at) {
                        let thoughts = oar_ai::think(&game.sim, player);
                        commands.extend(thoughts.into_iter().map(|payload| Command {
                            tick: at,
                            player,
                            payload,
                        }));
                    }
                }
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
                    && (scripted || !game.sim.is_over())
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
            // Once the match is over the others may leave as they like.
            if let Err(e) = result
                && (matches!(e, NetError::Desync { .. }) || scripted || !game.sim.is_over())
            {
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
    if game.over() {
        // No order is carried out any more; show the last tick as it ended.
        game.pending.clear();
        game.accumulator = tick;
    } else if steps == MAX_TICKS_PER_FRAME {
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
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
fn sync_views(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<content::Content>,
    mut cues: ResMut<audio::Cues>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    // Every view counts, with sprites or a plain shape.
    mut views: Query<(&mut UnitView, Option<&mut MeshMaterial2d<ColorMaterial>>)>,
    // Units already seen, so that one coming out of a building is not new.
    mut heard: Local<BTreeSet<UnitId>>,
) {
    let sim = &game.sim;
    let mut drawn = BTreeSet::new();
    for (mut view, material) in &mut views {
        drawn.insert(view.0);
        if let Some(unit) = sim.unit(view.0)
            && unit.is_complete() != view.1
        {
            view.1 = unit.is_complete();
            if let Some(mut material) = material {
                material.0 = materials.add(unit_color(sim, unit));
            }
        }
    }
    for unit in sim.units().iter().filter(|u| !drawn.contains(&u.id)) {
        let unit_type = sim.type_of(unit);
        // Start units come first; a later complete one was just trained.
        let trained = usize::try_from(unit.id.0).is_ok_and(|id| id >= game.setup.units.len());
        // A unit coming out of a building was heard when it was trained.
        let first_time = heard.insert(unit.id);
        if trained && first_time && unit.is_complete() && unit.owner == Some(game.player) {
            let civ = audio::civ_of(sim, &game.setup, unit.owner);
            cues.push(&unit_type.name, civ, audio::Occasion::Create);
        }
        let voice = Voice(unit_type.name.clone(), unit.owner);
        let graphics = content
            .sprites
            .as_ref()
            .and_then(|s| s.manifest.units.get(&unit_type.name));
        if let Some(graphics) = graphics.filter(|g| g.idle.is_some()) {
            commands.spawn((
                UnitView(unit.id, unit.is_complete()),
                voice,
                Sprited {
                    death: graphics.death.clone(),
                    owner: unit.owner.map(|p| usize::from(p.0)),
                    animal: unit_type.animal.is_some(),
                    ..default()
                },
                DespawnOnExit(AppState::Playing),
                Transform::from_translation(Vec3::new(0.0, 0.0, -10.0)),
                Visibility::default(),
            ));
            continue;
        }
        // A field without a sprite, such as AoK's dead farm, is only its
        // foundation terrain.
        if unit_type.passable && unit_type.foundation.is_some() {
            commands.spawn((
                UnitView(unit.id, unit.is_complete()),
                voice,
                DespawnOnExit(AppState::Playing),
                Transform::from_translation(Vec3::new(0.0, 0.0, -10.0)),
                Visibility::default(),
            ));
            continue;
        }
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
            voice,
            DespawnOnExit(AppState::Playing),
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
    time: Res<Time>,
    mut cues: ResMut<audio::Cues>,
    mut views: Query<UnitViewParts>,
) {
    let tick = content::tick_duration(&game.data);
    let alpha = (game.accumulator.as_secs_f32() / tick.as_secs_f32()).min(1.0);
    for (entity, view, mut transform, mut visibility, mut sprited, voice) in &mut views {
        let Some(unit) = game.sim.unit(view.0) else {
            // Gone while out of sight, it stays as remembered until the
            // player looks again, then is just not there.
            if *visibility != Visibility::Hidden
                && let Some(s) = sprited.as_mut()
                && let Some(site) = s.site
            {
                if !game.fog.sees_site(site) {
                    s.ghost = true;
                    continue;
                }
                if s.ghost {
                    commands.entity(entity).despawn();
                    continue;
                }
            }
            // A unit that went inside a building has not died: its view just
            // goes, and a new one appears when it comes out.
            if game.sim.garrisoned_in(view.0).is_some() {
                commands.entity(entity).despawn();
                continue;
            }
            // A unit the player saw die is heard dying.
            if let Some(Voice(unit_type, owner)) = voice
                && *visibility != Visibility::Hidden
            {
                let civ = audio::civ_of(&game.sim, &game.setup, *owner);
                cues.push_at(
                    audio::Sound::Unit(unit_type.clone(), audio::Occasion::Death),
                    civ,
                    Some(transform.translation.truncate()),
                );
            }
            // A player's unit that disappears has died, and a tree has been
            // chopped down: leave what falls.
            match sprited.and_then(|mut s| {
                if !sprites::leaves_corpse(s.death.is_some(), s.owner.is_some(), s.animal) {
                    return None;
                }
                Some((
                    s.death.clone()?,
                    s.owner.unwrap_or(0),
                    s.facing,
                    std::mem::take(&mut s.parts),
                ))
            }) {
                Some((graphic, owner, facing, parts)) => {
                    commands
                        .entity(entity)
                        .remove::<(UnitView, Sprited)>()
                        .insert(Corpse {
                            graphic,
                            owner,
                            facing,
                            parts,
                            started: time.elapsed_secs(),
                        });
                }
                None => commands.entity(entity).despawn(),
            }
            continue;
        };
        let shown = if game.fog.shows(&game.sim, game.player, unit) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
        if let Some(s) = sprited.as_mut() {
            s.site = game.fog.site(&game.sim, game.player, unit);
        }
        let from = view::screen_of(game.previous.get(&unit.id).copied().unwrap_or(unit.pos));
        let to = view::screen_of(unit.pos);
        let p = from.lerp(to, alpha) + footprint_offset(&game.sim, unit);
        // Lower on screen is closer to the viewer.
        let translation = p.extend(1.0 - p.y * 1e-5);
        if transform.translation != translation {
            transform.translation = translation;
        }
    }
}

/// What [`draw_units`] reads and changes of each unit view.
type UnitViewParts = (
    Entity,
    &'static UnitView,
    &'static mut Transform,
    &'static mut Visibility,
    Option<&'static mut Sprited>,
    Option<&'static Voice>,
);

/// Who a unit view speaks as: its type name and owner.
#[derive(Component)]
struct Voice(String, Option<PlayerId>);

/// A unit drawn with its sprites: its facing and its part entities.
#[derive(Component, Default)]
struct Sprited {
    facing: Option<f32>,
    parts: Vec<Entity>,
    /// The death graphic, played when a player's unit disappears.
    death: Option<String>,
    owner: Option<usize>,
    /// A wild animal: it dies with its death animation, and a carcass appears.
    animal: bool,
    /// Where it stands, if it can be remembered in the fog.
    site: Option<fog::Site>,
    /// Its parts show it as it was when it left sight; they are not redrawn.
    frozen: bool,
    /// It is gone, but the player has not seen that.
    ghost: bool,
}

/// What is left of a dead unit: its death graphic playing once, then fading.
#[derive(Component)]
struct Corpse {
    graphic: String,
    owner: usize,
    facing: Option<f32>,
    parts: Vec<Entity>,
    started: f32,
}

/// The villager job that gathers `kind`.
fn job_name(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Food => "food",
        ResourceKind::Wood => "wood",
        ResourceKind::Gold => "gold",
        ResourceKind::Stone => "stone",
    }
}

/// Picks each sprited unit's animation, angle and frame, and draws its parts.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
fn animate_sprites(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<content::Content>,
    time: Res<Time>,
    mut cache: ResMut<sprites::SheetCache>,
    mut images: ResMut<Assets<Image>>,
    mut units: Query<(Entity, &UnitView, &mut Sprited, &Transform, &Visibility)>,
    mut part_sprites: Query<SpritePart, Without<UnitView>>,
    mut cues: ResMut<audio::Cues>,
    mut sound_frames: Local<HashMap<Entity, (String, u16)>>,
    viewport: Res<view::Viewport>,
) {
    let Some(sheets) = &content.sprites else {
        return;
    };
    let sim = &game.sim;
    let sounds = content.sounds.as_deref();
    let mut seen = HashSet::new();
    for (entity, view, mut sprited, place, shown) in &mut units {
        let Some(unit) = sim.unit(view.0) else {
            continue;
        };
        // What is out of sight is drawn once as it was, and then left alone.
        let remembered = game.fog.remembers(sim, game.player, unit);
        if !remembered {
            sprited.frozen = false;
        } else if sprited.frozen {
            continue;
        }
        // Units never seen or off screen are not animated.
        if *shown == Visibility::Hidden
            || (!remembered && !viewport.shows(place.translation.truncate(), view::CULL_MARGIN))
        {
            for &part in &sprited.parts {
                if let Ok((_, _, mut visibility)) = part_sprites.get_mut(part) {
                    visibility.set_if_neq(Visibility::Hidden);
                }
            }
            continue;
        }
        let Some(graphics) = sheets.manifest.units.get(&sim.type_of(unit).name) else {
            continue;
        };
        let from = view::screen_of(game.previous.get(&unit.id).copied().unwrap_or(unit.pos));
        let to = view::screen_of(unit.pos);
        let moving = from.distance_squared(to) > 1e-6;
        let target = match unit.task() {
            Task::Gather { site } | Task::Build { site } | Task::Deliver { site, .. } => Some(site),
            Task::Attack { target }
            | Task::Convert { target, .. }
            | Task::Heal { target }
            | Task::Repair { target }
            | Task::Trade { target } => Some(target),
            Task::PickUp { relic: target } | Task::Deposit { building: target } => Some(target),
            Task::Garrison { building } => Some(building),
            Task::Idle | Task::Move => None,
        };
        let working = matches!(
            unit.task(),
            Task::Gather { .. }
                | Task::Build { .. }
                | Task::Attack { .. }
                | Task::Convert { .. }
                | Task::Heal { .. }
                | Task::Repair { .. }
        );
        if moving {
            sprited.facing = Some((to - from).to_angle());
        } else if let Some(target) = target.and_then(|t| sim.unit(t)) {
            let d = view::screen_of(target.pos) - to;
            if d.length_squared() > 1e-6 {
                sprited.facing = Some(d.to_angle());
            }
        }
        let mut role = sprites::role_of(sim.type_of(unit).footprint.is_some(), moving, working);
        // An attacker's animation keeps time with its blows.
        let seconds = |ticks: u32| ticks as f32 / oar_sim::TICKS_PER_SECOND as f32;
        let attack = if moving {
            AttackAnimation::Free
        } else {
            sim.attack_animation(unit.id)
        };
        let (attack_time, shooting) = match attack {
            AttackAnimation::Free => (None, false),
            AttackAnimation::Stand => {
                role = sprites::Role::Idle;
                (None, false)
            }
            AttackAnimation::Swinging(t) => (Some(seconds(t)), false),
            AttackAnimation::Shooting(t) => (Some(seconds(t)), true),
        };
        let carrying = unit
            .carrying
            .is_some_and(|(_, amount)| amount > oar_core::Fixed::ZERO);
        let job = match unit.task() {
            Task::Build { .. } => Some("build"),
            Task::Repair { .. } => Some("repair"),
            // A hunter shoots prey and butchers a carcass in its own animations.
            Task::Attack { target }
                if sim
                    .unit(target)
                    .is_some_and(|t| sim.type_of(t).animal.is_some()) =>
            {
                Some("hunt")
            }
            Task::Gather { site } | Task::Deliver { site, .. }
                if sim
                    .unit(site)
                    .is_some_and(|s| sim.type_of(s).lifetime.is_some()) =>
            {
                Some("butcher")
            }
            // A player's own supplier is a farm, worked by the farmer.
            Task::Gather { site } | Task::Deliver { site, .. }
                if sim.unit(site).is_some_and(|s| {
                    s.owner.is_some()
                        && sim
                            .type_of(s)
                            .supply
                            .is_some_and(|s| s.kind == ResourceKind::Food)
                }) =>
            {
                Some("farm")
            }
            Task::Gather { site } => sim
                .unit(site)
                .and_then(|s| sim.type_of(s).supply)
                .map(|s| job_name(s.kind)),
            _ => unit.carrying.map(|(kind, _)| job_name(kind)),
        };
        // A shooter whose attack animation is over stands until it shoots.
        if let Some(t) = attack_time
            && shooting
            && sprites::graphic_for(graphics, role, job, carrying)
                .and_then(|name| sheets.manifest.graphics.get(name))
                .is_some_and(|g| t >= f32::from(g.frames_per_angle) * g.frame_time.to_f32())
        {
            role = sprites::Role::Idle;
        }
        let attack_time = attack_time.filter(|_| role == sprites::Role::Work);
        let mut layers = sprites::parts(&sheets.manifest, graphics, role, job, carrying);
        // A tree that has been cut but holds wood lies felled; when it is
        // empty only its stump is left (`U-FELLED-TREE-1`).
        let felled = sim.felled(unit).then(|| sprited.death.clone()).flatten();
        if let Some(lying) = &felled {
            layers = vec![(lying.clone(), 0, 0)];
        }
        // A building with units inside flies a flag.
        let relic_inside = unit.garrisoned().iter().any(|g| sim.type_of(g).relic);
        layers.extend(sprites::garrison_flags(
            &sheets.manifest,
            graphics,
            !unit.garrisoned().is_empty(),
            relic_inside,
        ));
        // A wall's angle is how it joins its neighbours (`U-WALL-LINK-1`).
        let wall_angle =
            (sim.type_of(unit).class == oar_sim::build::WALL_CLASS).then(|| sim.wall_variant(unit));
        let player = unit.owner.map_or(0, |p| usize::from(p.0));
        // Each unit's animation starts at its own phase; a finished match
        // holds its frame.
        let clock = if game.over() {
            game.sim.tick() as f32 / oar_sim::TICKS_PER_SECOND as f32
        } else {
            time.elapsed_secs()
        };
        let elapsed = (clock + (unit.id.0 % 97) as f32 * 0.37) * game.data.game_speed.to_f32();
        let alpha = if unit.is_complete() { 1.0 } else { 0.5 };
        while sprited.parts.len() < layers.len() {
            let part = commands
                .spawn((
                    Sprite::default(),
                    Transform::default(),
                    Visibility::Hidden,
                    ChildOf(entity),
                ))
                .id();
            sprited.parts.push(part);
        }
        // Whether the unit's angles are variants, such as a forest's trees; a
        // carcass keeps lying the way it did.
        let t = sim.type_of(unit);
        let variants = t.speed.is_none()
            && t.lifetime.is_none()
            && sprites::graphic_for(graphics, role, job, carrying)
                .and_then(|name| sheets.manifest.graphics.get(name))
                .is_some_and(|g| g.random_facet);
        let tint = if remembered {
            terrain::fogged_tint()
        } else {
            Color::WHITE
        };
        // Whether every part could be drawn: its sheets may still be loading.
        let mut complete = true;
        for (i, &part) in sprited.parts.iter().enumerate() {
            let Ok((mut sprite, mut transform, mut visibility)) = part_sprites.get_mut(part) else {
                // Spawned this frame.
                complete = false;
                continue;
            };
            let shown = layers.get(i).and_then(|(name, dx, dy)| {
                let graphic = sheets.manifest.graphics.get(name)?;
                let is_trunk = felled.as_ref() == Some(name);
                let angle = wall_angle.unwrap_or_else(|| {
                    // A trunk lies to the left or the right by its stump's id.
                    if is_trunk {
                        return (unit.id.0 % u32::from(graphic.angles.max(1))) as u16;
                    }
                    sprited.facing.map_or_else(
                        || sprites::resting_angle(graphic.angles, variants, unit.id.0),
                        |a| {
                            let v = Vec2::from_angle(a);
                            sprites::facing(v.x, v.y, graphic.angles)
                        },
                    )
                });
                // A trunk has finished falling.
                let index = if is_trunk {
                    sprites::death_frame(graphic, angle, f32::MAX)
                } else if let Some(t) = attack_time {
                    // Once through; a pause holds the last frame.
                    sprites::death_frame(graphic, angle, t)
                } else {
                    sprites::frame_index(graphic, angle, elapsed)
                };
                let frame = graphic.frames.get(index)?;
                if frame.w == 0 || frame.h == 0 {
                    return None;
                }
                let image = cache.get(&sheets.dir, name, player, &mut images);
                complete &= image.is_some() || cache.is_settled(name, player);
                let image = image?;
                let local = (index % usize::from(graphic.frames_per_angle.max(1))) as u16;
                Some((image, *frame, *dx, *dy, name, local))
            });
            if let (Some(sounds), Some((.., name, local))) = (sounds, &shown)
                && !remembered
                && game.fog.shows(sim, game.player, unit)
            {
                let last = sound_frames
                    .get(&part)
                    .filter(|(n, _)| n == *name)
                    .map(|(_, f)| *f);
                if last != Some(*local) {
                    let civ = audio::civ_of(sim, &game.setup, unit.owner);
                    audio::graphic_sounds(
                        &mut cues,
                        &sounds.manifest,
                        name,
                        last,
                        *local,
                        &civ,
                        to,
                    );
                    sound_frames.insert(part, ((*name).clone(), *local));
                }
                seen.insert(part);
            }
            match shown {
                Some((image, frame, dx, dy, ..)) => {
                    let rect = Some(Rect::new(
                        frame.x as f32,
                        frame.y as f32,
                        (frame.x + frame.w) as f32,
                        (frame.y + frame.h) as f32,
                    ));
                    let color = tint.with_alpha(alpha);
                    // Only changes count: a changed sprite is prepared again
                    // for drawing.
                    if sprite.image != image || sprite.rect != rect || sprite.color != color {
                        sprite.image = image;
                        sprite.rect = rect;
                        sprite.color = color;
                    }
                    let offset = sprites::frame_offset(&frame, dx, dy);
                    // Later parts in front; parts stay within the unit's depth slot.
                    let translation = offset.extend(i as f32 * 1e-7);
                    if transform.translation != translation {
                        transform.translation = translation;
                    }
                    visibility.set_if_neq(Visibility::Inherited);
                }
                None => {
                    visibility.set_if_neq(Visibility::Hidden);
                }
            }
        }
        sprited.frozen = remembered && complete;
    }
    sound_frames.retain(|part, _| seen.contains(part));
}

/// A sprite drawing part of a unit.
type SpritePart = (
    &'static mut Sprite,
    &'static mut Transform,
    &'static mut Visibility,
);

/// A sprite drawing part of a corpse.
type CorpsePart = (&'static mut Sprite, &'static mut Transform);

/// Plays each corpse's death graphic once, fades it, then removes it.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
fn animate_corpses(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<content::Content>,
    time: Res<Time>,
    mut cache: ResMut<sprites::SheetCache>,
    mut images: ResMut<Assets<Image>>,
    corpses: Query<(Entity, &Corpse, &Transform, &Visibility)>,
    mut part_sprites: Query<CorpsePart, (Without<UnitView>, Without<Corpse>)>,
    mut cues: ResMut<audio::Cues>,
    mut sound_frames: Local<HashMap<Entity, u16>>,
) {
    let Some(sheets) = &content.sprites else {
        return;
    };
    sound_frames.retain(|corpse, _| corpses.contains(*corpse));
    for (entity, corpse, place, visibility) in &corpses {
        let elapsed = (time.elapsed_secs() - corpse.started) * game.data.game_speed.to_f32();
        let Some(graphic) = sheets.manifest.graphics.get(&corpse.graphic) else {
            commands.entity(entity).despawn();
            continue;
        };
        // A still death graphic, such as a felled tree's trunk, stays a while
        // before it fades (U-FELLED-TREE-1 in docs/de-unknowns.md).
        let length = if graphic.frame_time.to_f32() > 0.0 {
            graphic.frame_time.to_f32() * f32::from(graphic.frames_per_angle)
        } else {
            sprites::STILL_CORPSE_HOLD
        };
        let Some(alpha) = sprites::corpse_alpha(elapsed, length) else {
            commands.entity(entity).despawn();
            continue;
        };
        // Without a facing, a death graphic of a few angles has variants (a
        // trunk lying to the left or the right): each corpse shows its own.
        let angle = corpse.facing.map_or_else(
            || {
                if graphic.angles < 4 {
                    (entity.index_u32() % u32::from(graphic.angles.max(1))) as u16
                } else {
                    graphic.angles / 4
                }
            },
            |a| {
                let v = Vec2::from_angle(a);
                sprites::facing(v.x, v.y, graphic.angles)
            },
        );
        let index = sprites::death_frame(graphic, angle, elapsed);
        let frame = graphic.frames.get(index).copied();
        let local = (index % usize::from(graphic.frames_per_angle.max(1))) as u16;
        let last = sound_frames.get(&entity).copied();
        if let Some(sounds) = content.sounds.as_deref()
            && last != Some(local)
            && *visibility != Visibility::Hidden
        {
            audio::graphic_sounds(
                &mut cues,
                &sounds.manifest,
                &corpse.graphic,
                last,
                local,
                "",
                place.translation.truncate(),
            );
        }
        sound_frames.insert(entity, local);
        let image = cache.get(&sheets.dir, &corpse.graphic, corpse.owner, &mut images);
        for (i, &part) in corpse.parts.iter().enumerate() {
            let Ok((mut sprite, mut transform)) = part_sprites.get_mut(part) else {
                continue;
            };
            match (i, frame, &image) {
                (0, Some(frame), Some(image)) if frame.w > 0 && frame.h > 0 => {
                    sprite.image = image.clone();
                    sprite.rect = Some(Rect::new(
                        frame.x as f32,
                        frame.y as f32,
                        (frame.x + frame.w) as f32,
                        (frame.y + frame.h) as f32,
                    ));
                    // What lies in the fog is as dim as the ground.
                    let at = view::phys_of(place.translation.truncate()).tile();
                    let tint = match game.fog.tile(at) {
                        fog::TileFog::Visible => Color::WHITE,
                        _ => terrain::fogged_tint(),
                    };
                    sprite.color = tint.with_alpha(alpha);
                    transform.translation = sprites::frame_offset(&frame, 0, 0).extend(0.0);
                    commands.entity(part).insert(Visibility::Inherited);
                }
                _ => {
                    commands.entity(part).insert(Visibility::Hidden);
                }
            }
        }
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
        // Nothing of what is only remembered is live, its health neither.
        if unit.hp >= t.hp
            || !game.fog.shows(&game.sim, game.player, unit)
            || game.fog.remembers(&game.sim, game.player, unit)
        {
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

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use bevy::state::app::StatesPlugin;

    use bevy::text::EditableText;
    use bevy::ui_widgets::Activate;

    use super::{AppState, Game, Launch, add_lifecycle};
    use crate::menu::{Action, Field, MenuButton, MenuStatus};
    use crate::net::{Mode, Net};
    use crate::{PlayerId, lobby};
    use std::time::Duration;

    #[test]
    fn a_farm_is_bare_soil_until_it_is_built() {
        use oar_data::GameData;
        use oar_sim::{Command, CommandPayload, Sim};
        // The sandbox's house as AoK's farm, on terrains of its own.
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        for name in ["farm1", "farm_cnst1", "farm_cnst2", "farm_cnst3"] {
            let mut terrain = data.terrains[0].clone();
            terrain.name = name.into();
            data.terrains.push(terrain);
        }
        let farm = data.unit_type_id("house").unwrap();
        let t = &mut data.unit_types[usize::from(farm.0)];
        t.name = "farm".into();
        t.foundation = Some("farm1".into());
        let data = std::sync::Arc::new(data);
        let setup = crate::sandbox::setup(&data);
        let mut sim = Sim::new(data.clone(), &setup).unwrap();
        let villager = data.unit_type_id("villager").unwrap();
        let builder = sim
            .units()
            .iter()
            .find(|u| u.owner == Some(crate::sandbox::LOCAL_PLAYER) && u.unit_type == villager)
            .expect("a villager")
            .id;
        let near = sim.unit(builder).unwrap().pos.tile();
        let at = (-8..8)
            .flat_map(|ne| (-8..8).map(move |se| (ne, se)))
            .map(|(ne, se)| oar_core::Tile::new(near.ne + ne, near.se + se))
            .find(|&at| sim.can_place(farm, at))
            .expect("room for a farm");
        sim.step(&[Command {
            tick: 0,
            player: crate::sandbox::LOCAL_PLAYER,
            payload: CommandPayload::Build {
                units: vec![builder],
                unit_type: farm,
                at,
            },
        }])
        .unwrap();
        let id = sim.units().last().expect("placed").id;
        let mut seen = Vec::new();
        for _ in 0..2000 {
            let unit = sim.unit(id).expect("the farm");
            let terrain = super::foundation_terrain(&sim, unit).expect("a foundation");
            let name = data.terrains[usize::from(terrain.0)].name.clone();
            if seen.last() != Some(&name) {
                seen.push(name);
            }
            if unit.is_complete() {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(seen, ["farm_cnst1", "farm_cnst2", "farm_cnst3", "farm1"]);
    }

    /// A headless app with the game's lifecycle and nothing drawn.
    fn app(launch: Mode) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<ColorMaterial>()
            .init_asset::<Image>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(Launch {
                mode: launch,
                name: "test".into(),
            });
        add_lifecycle(&mut app, AppState::Menu, None);
        app.update();
        app
    }

    fn enter(app: &mut App, state: AppState) {
        app.world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(state);
        app.update();
    }

    fn tiles(app: &mut App) -> usize {
        app.world_mut()
            .query::<&crate::terrain::TerrainChunk>()
            .iter(app.world())
            .map(|c| c.tiles.len())
            .sum()
    }

    fn button(app: &mut App, action: Action) -> Entity {
        let mut buttons = app.world_mut().query::<(Entity, &MenuButton)>();
        let found = buttons
            .iter(app.world())
            .find(|(_, b)| b.0 == action)
            .map(|(e, _)| e);
        found.unwrap_or_else(|| panic!("no {action:?} button"))
    }

    fn press(app: &mut App, action: Action) {
        let entity = button(app, action);
        app.world_mut().trigger(Activate { entity });
        app.update();
    }

    fn state(app: &App) -> AppState {
        *app.world().resource::<State<AppState>>().get()
    }

    #[test]
    fn playing_from_the_start_screen_starts_the_sandbox() {
        let mut app = app(Mode::Host(1));
        press(&mut app, Action::Play);
        assert_eq!(state(&app), AppState::Playing);
        assert_eq!(app.world().resource::<Launch>().mode, Mode::Offline);
        assert!(app.world().get_resource::<Game>().is_some());
    }

    #[test]
    fn the_in_game_menu_saves_and_loads_a_game() {
        let dir = std::env::temp_dir().join(format!("oar-menu-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = app(Mode::Offline);
        app.insert_resource(crate::menu::SavesFolder(Some(dir.clone())));
        press(&mut app, Action::Play);
        app.update();
        assert_eq!(state(&app), AppState::Playing);
        for _ in 0..40 {
            app.update();
        }
        app.world_mut().resource_mut::<Game>().menu_open = true;
        app.update();
        press(&mut app, Action::OpenSave);
        app.update();
        press(&mut app, Action::SaveAs);
        let saved_tick = app.world().resource::<Game>().sim.tick();
        assert!(
            app.world().resource::<MenuStatus>().0.starts_with("Saved"),
            "{}",
            app.world().resource::<MenuStatus>().0
        );
        assert!(dir.join("save.save.ron").is_file());
        // The game moves on, then the save is loaded.
        {
            let mut game = app.world_mut().resource_mut::<Game>();
            game.menu_open = false;
        }
        for _ in 0..10 {
            app.update();
        }
        app.world_mut().resource_mut::<Game>().menu_open = true;
        app.update();
        press(&mut app, Action::OpenLoad);
        app.update();
        press(&mut app, Action::Slot(0));
        app.update();
        app.update();
        assert_eq!(state(&app), AppState::Playing);
        let game = app.world().resource::<Game>();
        assert_eq!(game.sim.tick(), saved_tick, "the saved moment is back");
        assert!(game.menu_open, "a loaded game starts paused");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_player_joins_the_lobby_picks_a_civilisation_and_the_host_starts_the_game() {
        let mut host = app(Mode::Host(0));
        host.add_systems(
            Update,
            super::advance_simulation.run_if(in_state(AppState::Playing)),
        );
        enter(&mut host, AppState::Playing);
        let addr = {
            let game = host.world().resource::<Game>();
            let Net::Hosting(lobby) = &game.net else {
                panic!("the host waits in its lobby")
            };
            lobby.local_addr().unwrap()
        };
        let addr = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, addr.port()));
        let mut guest = app(Mode::Join(addr));
        guest.add_systems(
            Update,
            super::advance_simulation.run_if(in_state(AppState::Playing)),
        );
        enter(&mut guest, AppState::Playing);
        let begin = std::time::Instant::now();
        let joined = |app: &App| {
            lobby::summary(
                app.world().resource::<Game>(),
                app.world().resource::<crate::content::Content>(),
            )
            .is_some_and(|s| s.full())
        };
        while !(joined(&host) && joined(&guest)) {
            host.update();
            guest.update();
            assert!(
                begin.elapsed() < Duration::from_secs(10),
                "the lobby never filled"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        // The lobby lists both, and the guest sees which place is theirs.
        let seen = lobby::summary(
            guest.world().resource::<Game>(),
            guest.world().resource::<crate::content::Content>(),
        )
        .unwrap();
        assert_eq!(seen.me, Some(1));
        assert_eq!(seen.rows.len(), 2);
        // The guest picks a civilisation; the host sees it, then starts.
        let in_lobby = |app: &App| {
            lobby::summary(
                app.world().resource::<Game>(),
                app.world().resource::<crate::content::Content>(),
            )
            .unwrap()
        };
        let before = in_lobby(&host).rows[1].1.clone();
        lobby::cycle_civ(&mut guest.world_mut().resource_mut::<Game>());
        let begin = std::time::Instant::now();
        while in_lobby(&host).rows[1].1 == before {
            host.update();
            guest.update();
            assert!(
                begin.elapsed() < Duration::from_secs(10),
                "the pick never arrived"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        {
            let content = host.world().resource::<crate::content::Content>().clone();
            lobby::start_hosted(&mut host.world_mut().resource_mut::<Game>(), &content).unwrap();
        }
        let begin = std::time::Instant::now();
        while !matches!(guest.world().resource::<Game>().net, Net::Playing(_)) {
            host.update();
            guest.update();
            assert!(
                begin.elapsed() < Duration::from_secs(10),
                "the guest never started"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(
            host.world().resource::<Game>().net,
            Net::Playing(_)
        ));
        assert_eq!(guest.world().resource::<Game>().player, PlayerId(1));
        // Both play on, and agree.
        for _ in 0..200 {
            host.update();
            guest.update();
            std::thread::sleep(Duration::from_millis(2));
        }
        let (h, g) = (
            host.world().resource::<Game>(),
            guest.world().resource::<Game>(),
        );
        assert!(h.sim.tick() > 0 && g.sim.tick() > 0, "both simulate");
        assert!(!matches!(h.net, Net::Ended(_)) && !matches!(g.net, Net::Ended(_)));
        // The guest resigns: both stop on the same tick, and neither waits for
        // the other, nor minds when it leaves.
        guest
            .world_mut()
            .resource_mut::<Game>()
            .pending
            .push(oar_sim::CommandPayload::Resign);
        for _ in 0..200 {
            host.update();
            guest.update();
            std::thread::sleep(Duration::from_millis(2));
        }
        let over_at = host.world().resource::<Game>().sim.tick();
        assert!(host.world().resource::<Game>().sim.is_over());
        assert_eq!(guest.world().resource::<Game>().sim.tick(), over_at);
        for _ in 0..20 {
            host.update();
            guest.update();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(host.world().resource::<Game>().sim.tick(), over_at);
        drop(guest);
        for _ in 0..20 {
            host.update();
            std::thread::sleep(Duration::from_millis(10));
        }
        let h = host.world().resource::<Game>();
        assert_eq!(h.sim.tick(), over_at);
        assert!(matches!(h.net, Net::Playing(_)), "no network complaint");
    }

    #[test]
    fn the_start_screen_shows_the_version() {
        let mut app = app(Mode::Offline);
        let texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        assert!(
            texts.iter().any(|t| t == &crate::version::full()),
            "the version {} is on the start screen: {texts:?}",
            crate::version::full()
        );
    }

    #[test]
    fn bad_fields_stay_in_the_menu() {
        let mut app = app(Mode::Offline);
        let mut fields = app.world_mut().query::<(&Field, &mut EditableText)>();
        for (field, mut text) in fields.iter_mut(app.world_mut()) {
            if *field == Field::Port {
                *text = EditableText::new("port");
            }
        }
        press(&mut app, Action::Host);
        assert_eq!(state(&app), AppState::Menu);
        assert_eq!(app.world().resource::<MenuStatus>().0, "bad port \"port\"");
    }

    #[test]
    fn failed_connections_return_to_the_menu() {
        let taken = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let mut app = app(Mode::Host(port));
        enter(&mut app, AppState::Playing);
        app.update();
        assert_eq!(state(&app), AppState::Menu);
        assert!(app.world().get_resource::<Game>().is_none());
        assert!(!app.world().resource::<MenuStatus>().0.is_empty());
    }

    #[test]
    fn hidden_windows_do_not_wait_for_vsync() {
        use bevy::window::PresentMode;
        let mut app = App::new();
        app.add_systems(Update, super::present_by_focus);
        let window = app
            .world_mut()
            .spawn(Window {
                focused: false,
                ..default()
            })
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Window>(window).unwrap().present_mode,
            PresentMode::AutoNoVsync
        );
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        app.update();
        assert_eq!(
            app.world().get::<Window>(window).unwrap().present_mode,
            PresentMode::AutoVsync
        );
    }

    /// Presses and releases a key over one frame.
    fn tap(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
    }

    fn playing(launch: Mode) -> App {
        let mut app = app(launch);
        app.add_systems(
            Update,
            super::advance_simulation.run_if(in_state(AppState::Playing)),
        );
        enter(&mut app, AppState::Playing);
        app
    }

    fn tick_after_a_while(app: &mut App) -> u64 {
        std::thread::sleep(std::time::Duration::from_millis(120));
        app.update();
        app.world().resource::<Game>().sim.tick()
    }

    #[test]
    fn the_game_menu_pauses_single_player() {
        let mut app = playing(Mode::Offline);
        tap(&mut app, KeyCode::F10);
        assert!(app.world().resource::<Game>().menu_open);
        button(&mut app, Action::Resume);
        let paused_at = app.world().resource::<Game>().sim.tick();
        assert_eq!(tick_after_a_while(&mut app), paused_at, "paused");
        press(&mut app, Action::Resume);
        assert!(!app.world().resource::<Game>().menu_open);
        tick_after_a_while(&mut app);
        assert!(tick_after_a_while(&mut app) > paused_at, "running again");
    }

    #[test]
    fn a_decided_match_stops() {
        let mut app = playing(Mode::Offline);
        app.world_mut()
            .resource_mut::<Game>()
            .pending
            .push(oar_sim::CommandPayload::Resign);
        tick_after_a_while(&mut app);
        let over_at = tick_after_a_while(&mut app);
        assert!(app.world().resource::<Game>().sim.is_over());
        assert_eq!(tick_after_a_while(&mut app), over_at, "stopped");
    }

    #[test]
    fn escape_cancels_placing_before_opening_the_menu() {
        let mut app = playing(Mode::Offline);
        let house = app
            .world()
            .resource::<Game>()
            .sim
            .data()
            .unit_type_id("house");
        app.world_mut().resource_mut::<Game>().placing = house;
        tap(&mut app, KeyCode::Escape);
        assert!(!app.world().resource::<Game>().menu_open);
        app.world_mut().resource_mut::<Game>().placing = None;
        tap(&mut app, KeyCode::Escape);
        assert!(app.world().resource::<Game>().menu_open);
        tap(&mut app, KeyCode::Escape);
        assert!(
            !app.world().resource::<Game>().menu_open,
            "Esc closes it again"
        );
    }

    #[test]
    fn escape_closes_a_build_menu_before_opening_the_menu() {
        let mut app = playing(Mode::Offline);
        app.world_mut().resource_mut::<Game>().build_menu = Some(crate::input::BuildMenu::Military);
        tap(&mut app, KeyCode::Escape);
        assert!(
            !app.world().resource::<Game>().menu_open,
            "with a build menu open, Esc is for the build menu"
        );
        // The hotkey system, which is not in this app, closes the build menu.
        app.world_mut().resource_mut::<Game>().build_menu = None;
        tap(&mut app, KeyCode::Escape);
        assert!(app.world().resource::<Game>().menu_open);
    }

    #[test]
    fn network_games_do_not_pause() {
        let mut app = playing(Mode::Host(0));
        tap(&mut app, KeyCode::F10);
        let game = app.world().resource::<Game>();
        assert!(game.menu_open && !game.paused());
    }

    #[test]
    fn leaving_returns_to_the_start_screen() {
        let mut app = playing(Mode::Offline);
        tap(&mut app, KeyCode::F10);
        press(&mut app, Action::Leave);
        app.update();
        assert_eq!(state(&app), AppState::Menu);
        assert!(app.world().get_resource::<Game>().is_none());
        button(&mut app, Action::Play);
    }

    #[test]
    fn eight_players_have_eight_colours() {
        let data = oar_bench::sandbox_data();
        let sim = oar_sim::Sim::new(
            data.clone(),
            &oar_bench::battle(&data, oar_bench::Size::FULL),
        )
        .unwrap();
        let mut colours = Vec::new();
        for p in 0..8 {
            let unit = sim
                .units()
                .iter()
                .find(|u| {
                    u.owner == Some(oar_sim::PlayerId(p))
                        && u.is_complete()
                        && sim.type_of(u).supply.is_none()
                })
                .expect("a unit of every player");
            let c = super::unit_color(&sim, unit).to_srgba().to_u8_array();
            assert!(!colours.contains(&c), "player {p} has its own colour");
            colours.push(c);
        }
    }

    #[test]
    fn each_unit_drawn_with_sprites_gets_one_view() {
        use oar_data::{SpriteManifest, UnitGraphics};

        let mut app = app(Mode::Offline);
        let mut content = crate::content::sandbox(None);
        let units = content
            .data
            .unit_types
            .iter()
            .map(|t| {
                let graphics = UnitGraphics {
                    idle: Some(format!("{}_idle", t.name)),
                    walk: None,
                    attack: None,
                    death: None,
                    annexes: Vec::new(),
                    garrison_flags: Vec::new(),
                    jobs: Default::default(),
                };
                (t.name.clone(), graphics)
            })
            .collect();
        content.sprites = Some(std::sync::Arc::new(crate::content::Sprites {
            dir: std::env::temp_dir(),
            manifest: SpriteManifest {
                units,
                ..SpriteManifest::default()
            },
        }));
        app.insert_resource(content);
        app.add_systems(
            Update,
            super::sync_views.run_if(in_state(AppState::Playing)),
        );
        enter(&mut app, AppState::Playing);
        for _ in 0..3 {
            app.update();
        }
        let units = app.world().resource::<Game>().sim.units().len();
        let views = app
            .world_mut()
            .query::<&super::UnitView>()
            .iter(app.world())
            .count();
        assert_eq!(views, units, "one view per unit, however many frames pass");
    }

    #[test]
    fn a_trained_unit_announces_itself_and_start_units_do_not() {
        use oar_sim::{Command, CommandPayload, TICKS_PER_SECOND};

        use crate::audio::{Cues, Occasion, Sound};

        let mut app = app(Mode::Offline);
        // Room to train: the sandbox starts at its population cap.
        let mut content = crate::content::sandbox(None);
        let data = std::sync::Arc::make_mut(&mut content.data);
        let centre = data.unit_type_id("town_center").unwrap();
        data.unit_types[usize::from(centre.0)].pop_space = 50;
        app.insert_resource(content);
        app.add_systems(
            Update,
            super::sync_views.run_if(in_state(AppState::Playing)),
        );
        enter(&mut app, AppState::Playing);
        app.update();
        let units_heard = |app: &App| -> Vec<crate::audio::Cue> {
            let cues = &app.world().resource::<Cues>().0;
            cues.iter()
                .filter(|c| matches!(c.sound, Sound::Unit(..)))
                .cloned()
                .collect()
        };
        assert!(units_heard(&app).is_empty(), "start units are quiet");
        assert!(
            app.world()
                .resource::<Cues>()
                .0
                .iter()
                .any(|c| c.sound == Sound::Event("civ_jingle".into())),
            "the civilisation's jingle opens the game"
        );

        let mut game = app.world_mut().resource_mut::<Game>();
        let player = game.player;
        let centre = game
            .sim
            .units()
            .iter()
            .find(|u| u.owner == Some(player) && game.sim.type_of(u).name == "town_center")
            .expect("a town centre")
            .id;
        let villager = game.sim.data().unit_type_id("villager").unwrap();
        let tick = game.sim.tick();
        super::step(
            &mut game,
            &[Command {
                tick,
                player,
                payload: CommandPayload::Train {
                    building: centre,
                    unit_type: villager,
                },
            }],
        );
        for _ in 0..30 * TICKS_PER_SECOND {
            super::step(&mut game, &[]);
        }
        app.update();
        let cues = units_heard(&app);
        assert_eq!(cues.len(), 1, "{cues:?}");
        assert_eq!(
            cues[0].sound,
            Sound::Unit("villager".into(), Occasion::Create)
        );
        assert!(
            !cues[0].civ.is_empty(),
            "spoken in the owner's civilisation"
        );
    }

    #[test]
    fn the_start_screen_runs_with_the_game_systems() {
        let mut app = app(Mode::Offline);
        super::add_game_systems(&mut app);
        app.update();
        app.update();
        assert_eq!(state(&app), AppState::Menu);
    }

    #[test]
    fn games_come_and_go_with_play() {
        let mut app = app(Mode::Offline);
        assert!(
            app.world().get_resource::<Game>().is_none(),
            "no game in the menu"
        );
        enter(&mut app, AppState::Playing);
        assert!(app.world().get_resource::<Game>().is_some());
        let first = tiles(&mut app);
        assert!(first > 0);
        enter(&mut app, AppState::Menu);
        assert!(app.world().get_resource::<Game>().is_none());
        assert_eq!(tiles(&mut app), 0, "the world went with the game");
        enter(&mut app, AppState::Playing);
        assert_eq!(tiles(&mut app), first, "a second game has one world");
    }

    /// A scratch saves folder, removed on drop.
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!("oar-main-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            Scratch(p.join("saves"))
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    #[test]
    fn a_loaded_game_is_paused_and_continues_the_save() {
        let dir = Scratch::new("load");
        let mut first = playing(Mode::Offline);
        for _ in 0..30 {
            first
                .world_mut()
                .resource_mut::<Game>()
                .sim
                .step(&[])
                .unwrap();
        }
        let (tick, checksum, data) = {
            let game = first.world().resource::<Game>();
            let file = crate::saves::capture(game, [10.0, 20.0, 2.0], "t", 5).unwrap();
            crate::saves::save_slot(&dir.0, &file).unwrap();
            (game.sim.tick(), game.sim.checksum(), game.data.clone())
        };

        let mut app = app(Mode::Offline);
        app.world_mut().spawn((Camera2d, Transform::default()));
        app.add_systems(
            Update,
            super::advance_simulation.run_if(in_state(AppState::Playing)),
        );
        app.add_systems(
            OnEnter(AppState::Playing),
            crate::saves::restore_camera.after(super::start_game),
        );
        let pending = crate::saves::prepare_load(Some(&dir.0), "t", &data, None).unwrap();
        app.insert_resource(pending);
        enter(&mut app, AppState::Playing);
        let game = app.world().resource::<Game>();
        assert!(game.paused());
        assert_eq!((game.sim.tick(), game.sim.checksum()), (tick, checksum));
        let (transform, projection) = app
            .world_mut()
            .query_filtered::<(&Transform, &Projection), With<Camera2d>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            crate::saves::camera_of(transform, projection),
            [10.0, 20.0, 2.0]
        );
        assert_eq!(tick_after_a_while(&mut app), tick, "paused");
        app.world_mut().resource_mut::<Game>().menu_open = false;
        tick_after_a_while(&mut app);
        assert!(tick_after_a_while(&mut app) > tick, "continues");
    }

    #[test]
    fn a_game_saved_at_the_exit_tick_loads() {
        let dir = Scratch::new("exit");
        let mut app = playing(Mode::Offline);
        app.world_mut().spawn((Camera2d, Transform::default()));
        app.insert_resource(super::ScreenshotPath(None))
            .init_resource::<super::Stopped>()
            .insert_resource(crate::saves::SaveAtExit {
                name: Some("at exit".into()),
                dir: Some(dir.0.clone()),
                failed: false,
            })
            .add_systems(Update, super::exit_at);
        let tick = app.world().resource::<Game>().sim.tick();
        app.world_mut().resource_mut::<Game>().stop_at = Some(tick);
        app.update();
        assert!(!app.world().resource::<crate::saves::SaveAtExit>().failed);
        let (file, _) =
            crate::saves::load_slot(&dir.0, "at exit", &crate::version::full()).unwrap();
        assert_eq!(file.tick, tick);
        assert_eq!(file.name, "at exit");
    }

    #[test]
    fn exit_at_works_with_no_camera_or_two() {
        for cameras in [0, 2] {
            let dir = Scratch::new(&format!("cams{cameras}"));
            let mut app = playing(Mode::Offline);
            for _ in 0..cameras {
                app.world_mut().spawn((Camera2d, Transform::default()));
            }
            app.insert_resource(super::ScreenshotPath(None))
                .init_resource::<super::Stopped>()
                .insert_resource(crate::saves::SaveAtExit {
                    name: Some("cams".into()),
                    dir: Some(dir.0.clone()),
                    failed: false,
                })
                .add_systems(Update, super::exit_at);
            let tick = app.world().resource::<Game>().sim.tick();
            app.world_mut().resource_mut::<Game>().stop_at = Some(tick);
            app.update();
            let (file, _) =
                crate::saves::load_slot(&dir.0, "cams", &crate::version::full()).unwrap();
            assert_eq!(file.tick, tick, "{cameras} cameras");
            if cameras == 0 {
                assert_eq!(file.client.camera, [0.0, 0.0, 1.0]);
            }
        }
    }
}
