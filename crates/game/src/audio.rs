//! Sound: unit voices, graphic and event sounds, music and ambience.
//!
//! Systems queue [`Cue`]s; [`play_cues`] picks one of the sound's files at
//! random and plays it, placed in the world when the cue has a position.
//! Music and ambience run on their own. Every choice uses the client's own
//! random numbers, never the simulation's, so sound never affects the game.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use bevy::audio::{
    AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, SpatialListener,
    SpatialScale, Volume,
};
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use oar_data::{SoundManifest, SoundSet};
use oar_sim::{GameSetup, PlayerId, Sim, UnitId};

use crate::content::Content;
use crate::opus_audio::OpusAudio;
use crate::settings::{Channel, Volumes};
use crate::{AppState, Game};

/// Seconds a track takes to fade out when the music changes.
const FADE: f32 = 1.5;
/// Effects playing at once, beyond which new ones are skipped.
const MAX_EFFECTS: usize = 24;
/// How far from the view's centre a placed sound is still heard, in view
/// half-widths.
const HEARING: f32 = 3.0;
/// Seconds between two "under attack" warnings.
const ATTACK_WARNING_GAP: f32 = 15.0;
/// Ambient loops playing at once.
const MAX_AMBIENCE: usize = 3;
/// The smallest share of the view a terrain needs to be heard.
const MIN_AMBIENCE_SHARE: f32 = 0.08;

/// When a unit makes a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occasion {
    Select,
    Command,
    Create,
    Death,
}

impl Occasion {
    /// The shortest time between two sounds of this occasion, in seconds,
    /// so clicking around or a battle does not pile them up.
    fn gap(self) -> f32 {
        match self {
            Occasion::Select | Occasion::Command => 0.4,
            Occasion::Create => 0.2,
            Occasion::Death => 0.15,
        }
    }

    fn volume(self) -> f32 {
        match self {
            Occasion::Death => 0.6,
            _ => 1.0,
        }
    }
}

/// What to play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A unit type's sound for an occasion.
    Unit(String, Occasion),
    /// A game or interface event, by the game's key (such as `age_up`).
    Event(String),
    /// A graphic's sound, by graphic name and index among its sounds.
    Graphic(String, usize),
}

impl Sound {
    /// The throttle key and the shortest gap between two of its sounds.
    fn throttle(&self) -> (String, f32) {
        match self {
            Sound::Unit(_, occasion) => (format!("unit {occasion:?}"), occasion.gap()),
            Sound::Event(key) => (format!("event {key}"), 0.25),
            Sound::Graphic(name, _) => (format!("graphic {name}"), 0.2),
        }
    }

    fn volume(&self) -> f32 {
        match self {
            Sound::Unit(_, occasion) => occasion.volume(),
            Sound::Event(_) => 0.9,
            Sound::Graphic(..) => 0.7,
        }
    }
}

/// A sound to play in a civilisation's voice, placed in the world (screen
/// coordinates) or heard everywhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub sound: Sound,
    pub civ: String,
    pub at: Option<Vec2>,
}

/// Sounds waiting to be played.
#[derive(Resource, Default)]
pub struct Cues(pub Vec<Cue>);

impl Cues {
    /// A unit type's sound, heard everywhere.
    pub fn push(&mut self, unit_type: &str, civ: String, occasion: Occasion) {
        self.push_at(Sound::Unit(unit_type.to_string(), occasion), civ, None);
    }

    pub fn push_at(&mut self, sound: Sound, civ: String, at: Option<Vec2>) {
        self.0.push(Cue { sound, civ, at });
    }

    /// A game or interface event's sound.
    pub fn event(&mut self, key: &str, civ: String) {
        self.push_at(Sound::Event(key.to_string()), civ, None);
    }
}

/// The civilisation name of `owner`, or empty for Gaia.
pub fn civ_of(sim: &Sim, setup: &GameSetup, owner: Option<PlayerId>) -> String {
    owner
        .and_then(|p| setup.civs.get(usize::from(p.0)))
        .map(|&civ| sim.data().civ(civ).name.clone())
        .unwrap_or_default()
}

/// The file to play for `cue`, chosen by `roll`, if there is any.
pub fn pick<'a>(manifest: &'a SoundManifest, cue: &Cue, roll: u64) -> Option<&'a str> {
    let set: &SoundSet = match &cue.sound {
        Sound::Unit(unit_type, occasion) => {
            let sounds = manifest.units.get(unit_type)?;
            match occasion {
                Occasion::Select => &sounds.select,
                Occasion::Command => &sounds.command,
                Occasion::Create => &sounds.create,
                Occasion::Death => &sounds.death,
            }
        }
        Sound::Event(key) => manifest.events.get(key)?,
        Sound::Graphic(name, index) => &manifest.graphics.get(name)?.get(*index)?.files,
    };
    let files = set.for_civ(&cue.civ);
    if files.is_empty() {
        return None;
    }
    Some(&files[(roll % files.len() as u64) as usize])
}

/// When each kind of sound last played.
#[derive(Default)]
pub struct Throttle(HashMap<String, f32>);

impl Throttle {
    /// Whether `sound` may play at `now` (seconds); if so, remembers it.
    pub fn allow(&mut self, sound: &Sound, now: f32) -> bool {
        let (key, gap) = sound.throttle();
        if self.0.get(&key).is_some_and(|&t| now - t < gap) {
            return false;
        }
        self.0.insert(key, now);
        true
    }
}

/// Whether an animation that showed frame `last` (none when it just
/// started) and now shows `now` passed `frame` on the way.
pub fn crossed(last: Option<u16>, now: u16, frame: u16) -> bool {
    match last {
        None => frame <= now,
        Some(last) if now >= last => last < frame && frame <= now,
        Some(last) => frame > last || frame <= now,
    }
}

/// Queues the sounds of `graphic` whose frames an animation passed going
/// from frame `last` to `now`.
pub fn graphic_sounds(
    cues: &mut Cues,
    manifest: &SoundManifest,
    graphic: &str,
    last: Option<u16>,
    now: u16,
    civ: &str,
    at: Vec2,
) {
    let Some(sounds) = manifest.graphics.get(graphic) else {
        return;
    };
    for (i, sound) in sounds.iter().enumerate() {
        if crossed(last, now, sound.frame) {
            cues.push_at(
                Sound::Graphic(graphic.to_string(), i),
                civ.to_string(),
                Some(at),
            );
        }
    }
}

/// The terrains to hear for a view holding `counts` tiles of each, with
/// their loudness: the largest few that cover enough of the view.
pub fn ambience_mix(counts: &BTreeMap<String, u32>) -> Vec<(String, f32)> {
    let total: u32 = counts.values().sum();
    if total == 0 {
        return Vec::new();
    }
    let mut shares: Vec<(String, f32)> = counts
        .iter()
        .map(|(name, &n)| (name.clone(), n as f32 / total as f32))
        .filter(|(_, share)| *share >= MIN_AMBIENCE_SHARE)
        .collect();
    shares.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    shares.truncate(MAX_AMBIENCE);
    shares
        .into_iter()
        .map(|(name, share)| (name, share.sqrt().min(1.0)))
        .collect()
}

/// A loaded sound file.
#[derive(Clone)]
enum Clip {
    Plain(Handle<AudioSource>),
    Opus(Handle<OpusAudio>),
}

/// Loaded sound files by name, and the client's random numbers.
#[derive(Resource, Default)]
pub struct Library {
    clips: HashMap<String, Clip>,
    rng: u64,
}

impl Library {
    fn roll(&mut self) -> u64 {
        if self.rng == 0 {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64);
            self.rng = nanos | 1;
        }
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    /// The clip of `file` in `dir`, loading it the first time.
    fn clip(
        &mut self,
        dir: &std::path::Path,
        file: &str,
        plain: &mut Assets<AudioSource>,
        opus: &mut Assets<OpusAudio>,
    ) -> Option<Clip> {
        if let Some(clip) = self.clips.get(file) {
            return Some(clip.clone());
        }
        let bytes: Arc<[u8]> = match std::fs::read(dir.join(file)) {
            Ok(bytes) => Arc::from(bytes),
            Err(e) => {
                warn!("sound {file} not played: {e}");
                return None;
            }
        };
        let clip = if file.ends_with(".opus") {
            Clip::Opus(opus.add(OpusAudio { bytes }))
        } else {
            Clip::Plain(plain.add(AudioSource { bytes }))
        };
        self.clips.insert(file.to_string(), clip.clone());
        Some(clip)
    }

    /// A shuffled copy of `files`.
    fn shuffled(&mut self, files: &[String]) -> Vec<String> {
        let mut out = files.to_vec();
        for i in (1..out.len()).rev() {
            let j = (self.roll() % (i as u64 + 1)) as usize;
            out.swap(i, j);
        }
        out
    }
}

/// Spawns a playing clip with `extra` components.
fn spawn_clip(
    commands: &mut Commands,
    clip: Clip,
    settings: PlaybackSettings,
    extra: impl Bundle,
) -> Entity {
    match clip {
        Clip::Plain(h) => commands.spawn((AudioPlayer(h), settings, extra)).id(),
        Clip::Opus(h) => commands
            .spawn((AudioPlayer::<OpusAudio>(h), settings, extra))
            .id(),
    }
}

/// What the player hears from: the view's centre and half size in world
/// (screen) units, and the camera's depth.
#[derive(Resource, Clone, Copy)]
pub struct Hearing {
    pub center: Vec2,
    pub half: Vec2,
    pub depth: f32,
}

impl Default for Hearing {
    fn default() -> Self {
        Hearing {
            center: Vec2::ZERO,
            half: Vec2::new(640.0, 360.0),
            depth: 0.0,
        }
    }
}

/// Follows the camera: where the player hears from, and the listener's
/// ears at the view's left and right edges.
pub fn listen(
    mut commands: Commands,
    viewport: Res<crate::view::Viewport>,
    mut hearing: ResMut<Hearing>,
    mut camera: Query<(Entity, &Transform, Option<&mut SpatialListener>), With<Camera2d>>,
) {
    let Ok((entity, transform, listener)) = camera.single_mut() else {
        return;
    };
    if viewport.half.x == f32::MAX {
        return;
    }
    let half = viewport.half;
    *hearing = Hearing {
        center: viewport.center,
        half,
        depth: transform.translation.z,
    };
    let ears = (Vec3::new(-half.x, 0.0, 0.0), Vec3::new(half.x, 0.0, 0.0));
    match listener {
        Some(mut listener) => {
            if (listener.left_ear_offset, listener.right_ear_offset) != ears {
                listener.left_ear_offset = ears.0;
                listener.right_ear_offset = ears.1;
            }
        }
        None => {
            commands.entity(entity).insert(SpatialListener {
                left_ear_offset: ears.0,
                right_ear_offset: ears.1,
            });
        }
    }
}

/// A short sound effect playing.
#[derive(Component)]
pub struct Effect;

/// Plays the queued cues.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
pub fn play_cues(
    mut commands: Commands,
    mut cues: ResMut<Cues>,
    content: Res<Content>,
    time: Res<Time>,
    volumes: Res<Volumes>,
    hearing: Res<Hearing>,
    mut throttle: Local<Throttle>,
    mut library: ResMut<Library>,
    plain: Option<ResMut<Assets<AudioSource>>>,
    opus: Option<ResMut<Assets<OpusAudio>>>,
    playing: Query<(), With<Effect>>,
) {
    let queued = std::mem::take(&mut cues.0);
    let (Some(sounds), Some(mut plain), Some(mut opus)) = (content.sounds.as_ref(), plain, opus)
    else {
        return;
    };
    let gain = volumes.gain(Channel::Effects);
    if gain <= 0.0 {
        return;
    }
    let now = time.elapsed_secs();
    let mut count = playing.iter().count();
    for cue in queued {
        if count >= MAX_EFFECTS {
            break;
        }
        if let Some(at) = cue.at
            && (at - hearing.center).length() > HEARING * hearing.half.x
        {
            continue;
        }
        let roll = library.roll();
        let Some(file) = pick(&sounds.manifest, &cue, roll) else {
            continue;
        };
        if !throttle.allow(&cue.sound, now) {
            continue;
        }
        let Some(clip) = library.clip(&sounds.dir, file, &mut plain, &mut opus) else {
            continue;
        };
        let mut settings =
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain * cue.sound.volume()));
        let mut place = Transform::default();
        if let Some(at) = cue.at {
            settings = settings
                .with_spatial(true)
                .with_spatial_scale(SpatialScale::new(1.0 / hearing.half.x));
            place = Transform::from_translation(at.extend(hearing.depth));
        }
        spawn_clip(&mut commands, clip, settings, (Effect, place));
        count += 1;
    }
}

/// The music state the player is in.
pub fn wanted_music(state: AppState, game: Option<&Game>) -> &'static str {
    let Some(game) = game.filter(|g| state == AppState::Playing && !g.in_lobby()) else {
        return "menu";
    };
    let sim = &game.sim;
    if sim.is_defeated(game.player) {
        return "defeat";
    }
    let others: Vec<PlayerId> = (0..game.setup.players)
        .map(PlayerId)
        .filter(|&p| p != game.player)
        .collect();
    if !others.is_empty() && others.iter().all(|&p| sim.is_defeated(p)) {
        "victory"
    } else {
        "game"
    }
}

/// A music track playing.
#[derive(Component)]
pub struct MusicTrack;

/// A track fading out: seconds left.
#[derive(Component)]
pub struct Fading(f32);

/// What the music is doing.
#[derive(Default)]
pub struct MusicPlayer {
    state: Option<&'static str>,
    order: Vec<String>,
    next: usize,
    current: Option<Entity>,
}

/// Plays the music of the player's state, one track after another.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
pub fn music(
    mut commands: Commands,
    state: Option<Res<State<AppState>>>,
    game: Option<Res<Game>>,
    content: Res<Content>,
    volumes: Res<Volumes>,
    mut player: Local<MusicPlayer>,
    mut library: ResMut<Library>,
    plain: Option<ResMut<Assets<AudioSource>>>,
    opus: Option<ResMut<Assets<OpusAudio>>>,
    tracks: Query<(), With<MusicTrack>>,
) {
    let (Some(sounds), Some(state), Some(mut plain), Some(mut opus)) =
        (content.sounds.as_ref(), state, plain, opus)
    else {
        return;
    };
    let wanted = wanted_music(*state.get(), game.as_deref());
    if player.state != Some(wanted) {
        if let Some(current) = player.current.take() {
            commands
                .entity(current)
                .remove::<MusicTrack>()
                .insert(Fading(FADE));
        }
        let files = sounds
            .manifest
            .music
            .get(wanted)
            .cloned()
            .unwrap_or_default();
        player.order = library.shuffled(&files);
        player.next = 0;
        player.state = Some(wanted);
    }
    if player.current.is_some_and(|e| tracks.get(e).is_err()) {
        player.current = None;
    }
    // Victory and defeat play once; the menu and game music go round.
    let once = matches!(wanted, "victory" | "defeat");
    if player.current.is_some()
        || player.order.is_empty()
        || (once && player.next >= player.order.len())
    {
        return;
    }
    if player.next >= player.order.len() {
        let order = std::mem::take(&mut player.order);
        player.order = library.shuffled(&order);
        player.next = 0;
    }
    let file = player.order[player.next].clone();
    player.next += 1;
    if let Some(clip) = library.clip(&sounds.dir, &file, &mut plain, &mut opus) {
        let settings =
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volumes.gain(Channel::Music)));
        player.current = Some(spawn_clip(&mut commands, clip, settings, MusicTrack));
    }
}

/// A music track and whether it is fading out.
type PlayingTrack = (
    Entity,
    Option<&'static mut AudioSink>,
    Option<&'static mut Fading>,
);

/// Music tracks, playing or fading.
type AnyTrack = Or<(With<MusicTrack>, With<Fading>)>;

/// Keeps music at its volume and fades out tracks that were replaced.
pub fn music_volume(
    mut commands: Commands,
    time: Res<Time>,
    volumes: Res<Volumes>,
    mut tracks: Query<PlayingTrack, AnyTrack>,
) {
    let gain = volumes.gain(Channel::Music);
    for (entity, sink, fading) in &mut tracks {
        let level = match fading {
            Some(mut fading) => {
                fading.0 -= time.delta_secs();
                if fading.0 <= 0.0 {
                    commands.entity(entity).despawn();
                    continue;
                }
                gain * fading.0 / FADE
            }
            None => gain,
        };
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(level));
        }
    }
}

/// An ambient loop: its terrain, its loudness now and the loudness it is
/// moving to.
#[derive(Component)]
pub struct Ambience {
    terrain: String,
    level: f32,
    target: f32,
}

/// How many tiles of each terrain with ambience the view shows.
fn view_terrains(game: &Game, sounds: &SoundManifest, hearing: &Hearing) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    let sim = &game.sim;
    const STEPS: i32 = 16;
    for i in 0..=STEPS {
        for j in 0..=STEPS {
            let offset = Vec2::new(
                (i as f32 / STEPS as f32) * 2.0 - 1.0,
                (j as f32 / STEPS as f32) * 2.0 - 1.0,
            ) * hearing.half;
            let tile = crate::view::phys_of(hearing.center + offset).tile();
            let Some(terrain) = sim.map().get(tile) else {
                continue;
            };
            let name = &sim.data().terrains[usize::from(terrain.0)].name;
            if sounds.terrains.contains_key(name) {
                *counts.entry(name.clone()).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// Plays a loop for each terrain the view mostly shows, fading loops in and
/// out as the camera moves.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
pub fn ambience(
    mut commands: Commands,
    game: Option<Res<Game>>,
    state: Option<Res<State<AppState>>>,
    content: Res<Content>,
    hearing: Res<Hearing>,
    time: Res<Time>,
    volumes: Res<Volumes>,
    mut timer: Local<f32>,
    mut library: ResMut<Library>,
    plain: Option<ResMut<Assets<AudioSource>>>,
    opus: Option<ResMut<Assets<OpusAudio>>>,
    mut loops: Query<(Entity, &mut Ambience, Option<&mut AudioSink>)>,
) {
    let (Some(sounds), Some(mut plain), Some(mut opus)) = (content.sounds.as_ref(), plain, opus)
    else {
        return;
    };
    *timer -= time.delta_secs();
    if *timer <= 0.0 {
        *timer = 0.5;
        let playing = state.is_some_and(|s| *s.get() == AppState::Playing);
        let mix = match game.as_deref().filter(|g| playing && !g.in_lobby()) {
            Some(game) => ambience_mix(&view_terrains(game, &sounds.manifest, &hearing)),
            None => Vec::new(),
        };
        let mut heard = BTreeSet::new();
        for (_, mut ambience, _) in &mut loops {
            ambience.target = mix
                .iter()
                .find(|(t, _)| *t == ambience.terrain)
                .map_or(0.0, |(_, v)| *v);
            heard.insert(ambience.terrain.clone());
        }
        for (terrain, target) in mix {
            if heard.contains(&terrain) {
                continue;
            }
            let Some(file) = sounds
                .manifest
                .terrains
                .get(&terrain)
                .and_then(|f| f.first())
            else {
                continue;
            };
            if let Some(clip) = library.clip(&sounds.dir, file, &mut plain, &mut opus) {
                let settings = PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0));
                spawn_clip(
                    &mut commands,
                    clip,
                    settings,
                    Ambience {
                        terrain,
                        level: 0.0,
                        target,
                    },
                );
            }
        }
    }
    let gain = volumes.gain(Channel::Ambience);
    let step = time.delta_secs() * 0.6;
    for (entity, mut ambience, sink) in &mut loops {
        let difference = ambience.target - ambience.level;
        ambience.level += difference.clamp(-step, step);
        if ambience.target == 0.0 && ambience.level <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(ambience.level * gain));
        }
    }
}

/// Clicks of the menus' buttons.
pub fn click(event: On<Activate>, buttons: Query<(), With<Button>>, mut cues: ResMut<Cues>) {
    if buttons.get(event.entity).is_ok() {
        cues.event("button_select", String::new());
    }
}

/// What the game looked like when [`game_events`] last ran.
#[derive(Default)]
pub struct Watch {
    tick: Option<u64>,
    researched: BTreeSet<usize>,
    hit_points: BTreeMap<UnitId, u32>,
    last_warning: Option<f32>,
    feedback: Option<String>,
    /// The player's buildings whose bell is rung.
    bells: BTreeSet<UnitId>,
}

fn bells(sim: &Sim, player: PlayerId) -> BTreeSet<UnitId> {
    sim.units()
        .iter()
        .filter(|u| u.owner == Some(player) && u.bell_rung())
        .map(|u| u.id)
        .collect()
}

/// Sounds for what happens to the local player: the civilisation's jingle
/// at the start, refused orders, research, ages and attacks.
pub fn game_events(
    game: Option<Res<Game>>,
    time: Res<Time>,
    mut cues: ResMut<Cues>,
    mut watch: Local<Watch>,
) {
    let Some(game) = game.filter(|g| !g.in_lobby()) else {
        *watch = Watch::default();
        return;
    };
    let sim = &game.sim;
    let player = game.player;
    let civ = civ_of(sim, &game.setup, Some(player));
    let researched = |sim: &Sim| -> BTreeSet<usize> {
        (0..sim.data().techs.len())
            .filter(|&t| sim.has_researched(player, oar_data::TechId(t as u16)))
            .collect()
    };
    let own_hp = |sim: &Sim| -> BTreeMap<UnitId, u32> {
        sim.units()
            .iter()
            .filter(|u| u.owner == Some(player))
            .map(|u| (u.id, u.hp))
            .collect()
    };
    if game.is_added() || watch.tick.is_none() {
        *watch = Watch {
            tick: Some(sim.tick()),
            researched: researched(sim),
            hit_points: own_hp(sim),
            bells: bells(sim, player),
            ..Watch::default()
        };
        cues.event("civ_jingle", civ.clone());
    }
    let feedback = game.feedback.as_ref().map(|(m, _)| m.clone());
    if feedback.is_some() && feedback != watch.feedback {
        cues.event("error", civ.clone());
    }
    watch.feedback = feedback;
    if watch.tick == Some(sim.tick()) {
        return;
    }
    watch.tick = Some(sim.tick());
    let now = researched(sim);
    for &tech in now.difference(&watch.researched) {
        let age = sim.data().techs[tech].name.ends_with("_age");
        cues.event(if age { "age_up" } else { "tech_researched" }, civ.clone());
    }
    watch.researched = now;
    let rung = bells(sim, player);
    if rung.difference(&watch.bells).next().is_some() {
        cues.event("town_bell", civ.clone());
    }
    // A building that fell has not called anyone back.
    if watch
        .bells
        .difference(&rung)
        .any(|&id| sim.unit(id).is_some())
    {
        cues.event("town_recall", civ.clone());
    }
    watch.bells = rung;
    let hp = own_hp(sim);
    let hurt = hp
        .iter()
        .any(|(id, &h)| watch.hit_points.get(id).is_some_and(|&before| h < before));
    let seconds = time.elapsed_secs();
    if hurt
        && watch
            .last_warning
            .is_none_or(|t| seconds - t >= ATTACK_WARNING_GAP)
    {
        cues.event("under_attack", civ.clone());
        watch.last_warning = Some(seconds);
    }
    watch.hit_points = hp;
}

/// Adds what decides on sounds, in the menus and in games; [`add_playback`]
/// adds playing them.
pub fn add(app: &mut App) {
    app.init_resource::<Cues>()
        .init_resource::<Library>()
        .init_resource::<Hearing>()
        .init_resource::<Volumes>()
        .init_resource::<crate::settings::SettingsFile>()
        .add_systems(
            Update,
            (
                listen,
                game_events,
                music,
                music_volume,
                ambience,
                crate::settings::show_volumes,
            ),
        )
        .add_observer(click)
        .add_observer(crate::settings::press_volume);
}

/// Adds playing the queued sounds, which needs Bevy's audio.
pub fn add_playback(app: &mut App) {
    use bevy::audio::AddAudioSource;
    app.add_audio_source::<OpusAudio>()
        .add_systems(PostUpdate, play_cues);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use oar_data::{GraphicSound, SoundManifest, SoundSet, UnitSounds};

    use super::{Cue, Occasion, Sound, Throttle, ambience_mix, crossed, pick};

    fn set(any: &[&str], civs: &[(&str, &[&str])]) -> SoundSet {
        SoundSet {
            any: any.iter().map(|s| s.to_string()).collect(),
            civs: civs
                .iter()
                .map(|(c, f)| (c.to_string(), f.iter().map(|s| s.to_string()).collect()))
                .collect(),
        }
    }

    fn manifest() -> SoundManifest {
        SoundManifest {
            units: BTreeMap::from([(
                "villager".to_string(),
                UnitSounds {
                    select: set(
                        &[],
                        &[
                            ("british", &["yes1.ogg", "yes2.ogg"]),
                            ("franks", &["oui.ogg"]),
                        ],
                    ),
                    death: set(&["argh.wav"], &[]),
                    ..UnitSounds::default()
                },
            )]),
            events: BTreeMap::from([("age_up".to_string(), set(&["fanfare.ogg"], &[]))]),
            graphics: BTreeMap::from([(
                "swordsman_attack".to_string(),
                vec![
                    GraphicSound {
                        frame: 0,
                        files: set(&["swing.ogg"], &[]),
                    },
                    GraphicSound {
                        frame: 6,
                        files: set(&["clang.ogg"], &[]),
                    },
                ],
            )]),
            ..SoundManifest::default()
        }
    }

    fn unit(unit_type: &str, civ: &str, occasion: Occasion) -> Cue {
        Cue {
            sound: Sound::Unit(unit_type.into(), occasion),
            civ: civ.into(),
            at: None,
        }
    }

    #[test]
    fn the_owner_s_voice_is_picked_by_the_roll() {
        let m = manifest();
        let select = unit("villager", "british", Occasion::Select);
        assert_eq!(pick(&m, &select, 0), Some("yes1.ogg"));
        assert_eq!(pick(&m, &select, 1), Some("yes2.ogg"));
        assert_eq!(pick(&m, &select, 2), Some("yes1.ogg"));
        assert_eq!(
            pick(&m, &unit("villager", "franks", Occasion::Select), 7),
            Some("oui.ogg")
        );
        assert_eq!(
            pick(&m, &unit("villager", "", Occasion::Death), 3),
            Some("argh.wav")
        );
        assert_eq!(
            pick(&m, &unit("villager", "franks", Occasion::Command), 0),
            None
        );
        assert_eq!(
            pick(&m, &unit("knight", "franks", Occasion::Select), 0),
            None
        );
    }

    #[test]
    fn events_and_graphics_have_their_own_files() {
        let m = manifest();
        let cue = |sound| Cue {
            sound,
            civ: String::new(),
            at: None,
        };
        assert_eq!(
            pick(&m, &cue(Sound::Event("age_up".into())), 5),
            Some("fanfare.ogg")
        );
        assert_eq!(pick(&m, &cue(Sound::Event("victory".into())), 5), None);
        assert_eq!(
            pick(&m, &cue(Sound::Graphic("swordsman_attack".into(), 1)), 0),
            Some("clang.ogg")
        );
        assert_eq!(
            pick(&m, &cue(Sound::Graphic("swordsman_attack".into(), 2)), 0),
            None
        );
    }

    #[test]
    fn sounds_of_one_kind_keep_a_gap() {
        let mut t = Throttle::default();
        let select = Sound::Unit("villager".into(), Occasion::Select);
        assert!(t.allow(&select, 10.0));
        assert!(
            !t.allow(&Sound::Unit("knight".into(), Occasion::Select), 10.1),
            "too soon"
        );
        assert!(
            t.allow(&Sound::Unit("villager".into(), Occasion::Death), 10.1),
            "other occasions are separate"
        );
        assert!(t.allow(&Sound::Graphic("a".into(), 0), 10.1));
        assert!(
            t.allow(&Sound::Graphic("b".into(), 0), 10.1),
            "each graphic is separate"
        );
        assert!(!t.allow(&Sound::Graphic("a".into(), 1), 10.2));
        assert!(t.allow(&select, 10.5));
    }

    #[test]
    fn a_sound_frame_counts_once_per_pass() {
        assert!(
            crossed(None, 0, 0),
            "a sound on the first frame plays at the start"
        );
        assert!(!crossed(None, 2, 5));
        assert!(crossed(Some(4), 6, 5));
        assert!(!crossed(Some(5), 6, 5), "already passed");
        assert!(!crossed(Some(5), 5, 5), "same frame");
        assert!(
            crossed(Some(9), 1, 0),
            "wrapping around passes the first frame"
        );
        assert!(crossed(Some(9), 1, 10));
        assert!(!crossed(Some(9), 1, 5));
    }

    #[test]
    fn the_view_hears_its_largest_terrains() {
        let counts = BTreeMap::from([
            ("grass".to_string(), 60),
            ("water".to_string(), 25),
            ("forest".to_string(), 10),
            ("beach".to_string(), 5),
        ]);
        let mix = ambience_mix(&counts);
        let names: Vec<&str> = mix.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["grass", "water", "forest"], "beach is too small");
        assert!(
            (mix[1].1 - 0.5).abs() < 1e-6,
            "loudness is the share's square root"
        );
        assert!(ambience_mix(&BTreeMap::new()).is_empty());
    }
}
