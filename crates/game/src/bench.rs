//! `--bench FILE`: plays the heavy eight-player battle of `oar-bench` with
//! every unit in view, sweeps the camera over it without vsync in a 1080p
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

/// A benchmark run: where its figures go and the frame times so far.
#[derive(Resource, Debug)]
pub struct BenchRun {
    pub out: PathBuf,
    frames: Vec<f32>,
    /// When the run started, and the tick measuring started at.
    started: Option<f32>,
    first_tick: Option<u64>,
}

impl BenchRun {
    pub fn new(out: PathBuf) -> BenchRun {
        BenchRun {
            out,
            frames: Vec::new(),
            started: None,
            first_tick: None,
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
    let map = f32::from(game.sim.map().width());
    let middle = oar_core::Tile::new(
        i32::from(game.sim.map().width()) / 2,
        i32::from(game.sim.map().height()) / 2,
    );
    let centre = crate::view::screen_of(middle.center());
    // Round the ring of bases, a third of the map from the middle.
    let angle = t * 0.35;
    let reach = map / 3.0 * crate::view::TILE_W / 2.0;
    let (transform, projection) = &mut *camera;
    transform.translation.x = centre.x + angle.cos() * reach;
    transform.translation.y = centre.y + angle.sin() * reach / 2.0;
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
}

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
    }
}

#[cfg(test)]
mod tests {
    use super::summarize;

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
