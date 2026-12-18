//! `--bench FILE`: plays the heavy eight-player battle of `oar-bench` with
//! every unit in view, takes the camera from base to base without vsync in a 1080p
//! window, and writes frame-time figures to FILE. `OAR_BENCH_ZOOM` holds
//! the zoom at one level instead of sweeping it.

use std::path::PathBuf;

use bevy::prelude::*;
use serde::Serialize;

use crate::Game;

/// Seconds before measuring starts, while sheets load and caches fill.
const WARM_UP: f32 = 3.0;
/// Seconds measured.
const MEASURED: f32 = 30.0;

/// Seconds the camera stays at a base, and seconds it takes to the next.
const DWELL: f32 = 3.0;
const TRAVEL: f32 = 1.5;

/// Where the camera is `t` seconds into a round of `stops`: at each in turn,
/// with a smooth move between.
fn camera_at(stops: &[Vec2], t: f32) -> Vec2 {
    if stops.is_empty() {
        return Vec2::ZERO;
    }
    let leg = DWELL + TRAVEL;
    let t = t.rem_euclid(leg * stops.len() as f32);
    let (i, within) = ((t / leg) as usize, t % leg);
    let (from, to) = (stops[i], stops[(i + 1) % stops.len()]);
    if within < DWELL {
        from
    } else {
        let x = (within - DWELL) / TRAVEL;
        from.lerp(to, x * x * (3.0 - 2.0 * x))
    }
}

/// The middle of each player's units on screen.
fn bases(game: &Game) -> Vec<Vec2> {
    let mut sums: std::collections::BTreeMap<u8, (Vec2, f32)> = Default::default();
    for unit in game.sim.units().iter().filter(|u| u.owner.is_some()) {
        let entry = sums.entry(unit.owner.map_or(0, |p| p.0)).or_default();
        entry.0 += crate::view::screen_of(unit.pos);
        entry.1 += 1.0;
    }
    sums.into_values().map(|(sum, n)| sum / n).collect()
}

/// A benchmark run: where its figures go and the frame times so far.
#[derive(Resource, Debug)]
pub struct BenchRun {
    pub out: PathBuf,
    frames: Vec<f32>,
    /// When the run started, and the tick measuring started at.
    started: Option<f32>,
    first_tick: Option<u64>,
    /// The middle of each player's units, where the camera stops.
    stops: Vec<Vec2>,
}

impl BenchRun {
    pub fn new(out: PathBuf) -> BenchRun {
        BenchRun {
            out,
            frames: Vec::new(),
            started: None,
            first_tick: None,
            stops: Vec::new(),
        }
    }
}

/// Sweeps the camera around the battle, zooming in and out, records frame
/// times, and writes the figures and closes the game when done.
pub fn run(
    time: Res<Time>,
    game: Res<Game>,
    mut bench: ResMut<BenchRun>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    let started = *bench.started.get_or_insert(now);
    let t = now - started;
    if bench.stops.is_empty() {
        bench.stops = bases(&game);
    }
    let (transform, projection) = &mut *camera;
    let at = camera_at(&bench.stops, t);
    transform.translation.x = at.x;
    transform.translation.y = at.y;
    if let Projection::Orthographic(ortho) = &mut **projection {
        ortho.scale = std::env::var("OAR_BENCH_ZOOM")
            .ok()
            .and_then(|z| z.parse().ok())
            .unwrap_or(1.75 + 1.25 * (t * 0.5).sin());
    }
    if t < WARM_UP {
        return;
    }
    bench.first_tick.get_or_insert(game.sim.tick());
    bench.frames.push(time.delta_secs());
    if t >= WARM_UP + MEASURED {
        let ticks = game.sim.tick() - bench.first_tick.unwrap_or(0);
        let report = summarize(&bench.frames, ticks);
        let text = ron::ser::to_string_pretty(&report, ron::ser::PrettyConfig::default())
            .expect("a report serialises");
        info!("benchmark: {text}");
        if let Err(e) = std::fs::write(&bench.out, text) {
            error!(
                "benchmark report not written to {}: {e}",
                bench.out.display()
            );
        }
        exit.write(AppExit::Success);
    }
}

/// What a run measured.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct FrameReport {
    pub frames: usize,
    pub avg_fps: f32,
    pub avg_ms: f32,
    pub p99_ms: f32,
    pub worst_ms: f32,
    /// Frames per second over the slowest 1% of frames.
    pub low_1_percent_fps: f32,
    /// Simulation ticks per second reached, 20 when it keeps up.
    pub ticks_per_second: f32,
    /// The average sits on a display's refresh rate: the compositor or the
    /// display held the frames back, so the run says little about the game.
    /// Run again with the window out of focus or on another display.
    pub display_capped: bool,
}

/// Common refresh rates, in frames per second.
const REFRESH_RATES: [f32; 7] = [30.0, 60.0, 75.0, 90.0, 120.0, 144.0, 165.0];

/// Figures for frame times in seconds over a run that simulated `ticks`.
pub fn summarize(frames: &[f32], ticks: u64) -> FrameReport {
    if frames.is_empty() {
        return FrameReport::default();
    }
    let total: f32 = frames.iter().sum();
    let mut sorted = frames.to_vec();
    sorted.sort_by(f32::total_cmp);
    let n = sorted.len();
    let p99 = sorted[((n - 1) as f32 * 0.99).round() as usize];
    let slowest = &sorted[n - n.div_ceil(100)..];
    let slowest_avg = slowest.iter().sum::<f32>() / slowest.len() as f32;
    FrameReport {
        frames: n,
        avg_fps: n as f32 / total,
        avg_ms: total / n as f32 * 1000.0,
        p99_ms: p99 * 1000.0,
        worst_ms: sorted[n - 1] * 1000.0,
        low_1_percent_fps: 1.0 / slowest_avg,
        ticks_per_second: ticks as f32 / total,
        display_capped: REFRESH_RATES
            .iter()
            .any(|rate| (n as f32 / total - rate).abs() < rate * 0.005),
    }
}

#[cfg(test)]
mod tests {
    use bevy::math::Vec2;

    use super::{DWELL, TRAVEL, camera_at, summarize};

    #[test]
    fn a_run_stuck_at_a_refresh_rate_is_flagged_as_capped_by_the_display() {
        let at_60 = summarize(&vec![1.0 / 60.0; 600], 200);
        assert!(at_60.display_capped, "{at_60:?}");
        let at_144 = summarize(&vec![1.0 / 144.0; 600], 200);
        assert!(at_144.display_capped, "{at_144:?}");
        let fast = summarize(&vec![1.0 / 400.0; 600], 200);
        assert!(!fast.display_capped, "{fast:?}");
        let slow = summarize(&vec![1.0 / 47.0; 600], 200);
        assert!(
            !slow.display_capped,
            "a slow game is a result, not a cap: {slow:?}"
        );
    }

    #[test]
    fn the_camera_stays_at_each_base_then_moves_to_the_next() {
        let stops = [
            Vec2::new(0.0, 0.0),
            Vec2::new(1000.0, 0.0),
            Vec2::new(1000.0, 500.0),
        ];
        assert_eq!(camera_at(&stops, 0.0), stops[0]);
        assert_eq!(
            camera_at(&stops, DWELL * 0.9),
            stops[0],
            "still at the first"
        );
        let halfway = camera_at(&stops, DWELL + TRAVEL / 2.0);
        assert!(
            halfway.x > 100.0 && halfway.x < 900.0 && halfway.y == 0.0,
            "{halfway:?}"
        );
        assert_eq!(camera_at(&stops, DWELL + TRAVEL), stops[1]);
        let cycle = 3.0 * (DWELL + TRAVEL);
        assert_eq!(camera_at(&stops, cycle), stops[0], "round again");
        assert_eq!(camera_at(&[], 5.0), Vec2::ZERO);
    }

    #[test]
    fn figures_come_from_the_frame_times() {
        // 99 frames of 10 ms and one of 50 ms: one second in all.
        let mut frames = vec![0.010; 99];
        frames.push(0.050);
        let r = summarize(&frames, 20);
        assert_eq!(r.frames, 100);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(close(r.avg_ms, 10.4), "{r:?}");
        assert!(close(r.avg_fps, 100.0 / 1.04), "{r:?}");
        assert!(close(r.worst_ms, 50.0), "{r:?}");
        assert!(
            close(r.p99_ms, 10.0),
            "the 99th percentile is the 99th frame: {r:?}"
        );
        assert!(
            close(r.low_1_percent_fps, 20.0),
            "the slowest 1% is the one 50 ms frame: {r:?}"
        );
        assert!(close(r.ticks_per_second, 20.0 / 1.04), "{r:?}");
        assert_eq!(summarize(&[], 0).frames, 0);
    }
}
