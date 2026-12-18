//! Times the simulation and the computer players on a heavy scripted
//! battle, and checks the result against a budget.
//!
//! ```sh
//! cargo run --release -p oar-bench -- [--small] [--ticks N] [--budget FILE] [--out FILE]
//! ```
//!
//! With `OAR_BENCH_SLOW=1` set, every tick over 20 ms is printed.

use std::time::Instant;

use oar_bench::{FIGHT_AT, Size, TICKS, battle, sandbox_data, script};
use oar_sim::{Command, PlayerId, Sim};
use serde::{Deserialize, Serialize};

/// What a run measured, in milliseconds.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Report {
    units: usize,
    /// Units left at the end, so a run shows the armies met.
    units_at_end: usize,
    ticks: u64,
    tick_avg_ms: f64,
    tick_p99_ms: f64,
    tick_max_ms: f64,
    /// The computer players' thinking in one tick that has any.
    ai_avg_ms: f64,
    ai_max_ms: f64,
}

/// The most each figure may be; missing ones are not checked.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Budget {
    tick_avg_ms: Option<f64>,
    tick_p99_ms: Option<f64>,
    ai_avg_ms: Option<f64>,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn run(size: Size, ticks: u64) -> Report {
    let data = sandbox_data();
    let mut sim = Sim::new(data.clone(), &battle(&data, size)).expect("a valid battle");
    let units = sim.units().len();
    let mut tick_ms = Vec::new();
    let mut ai_ms = Vec::new();
    for tick in 0..ticks {
        let mut commands: Vec<Command> = script(&sim, tick, FIGHT_AT);
        let thinking: Vec<PlayerId> = (0..size.players)
            .map(PlayerId)
            .filter(|&p| oar_ai::thinks_at(p, tick))
            .collect();
        if !thinking.is_empty() {
            let start = Instant::now();
            for player in thinking {
                commands.extend(
                    oar_ai::think(&sim, player)
                        .into_iter()
                        .map(|payload| Command {
                            tick,
                            player,
                            payload,
                        }),
                );
            }
            ai_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let start = Instant::now();
        sim.step(&commands).expect("scripted commands are valid");
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if std::env::var_os("OAR_BENCH_SLOW").is_some() && ms > 20.0 {
            eprintln!("tick {tick}: {ms:.1} ms, {} commands", commands.len());
        }
        tick_ms.push(ms);
    }
    let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
    let mut sorted = tick_ms.clone();
    sorted.sort_by(f64::total_cmp);
    Report {
        units,
        units_at_end: sim.units().len(),
        ticks,
        tick_avg_ms: avg(&tick_ms),
        tick_p99_ms: percentile(&sorted, 0.99),
        tick_max_ms: max(&tick_ms),
        ai_avg_ms: avg(&ai_ms),
        ai_max_ms: max(&ai_ms),
    }
}

/// The figures over budget, as messages.
fn over_budget(report: &Report, budget: &Budget) -> Vec<String> {
    let checks = [
        ("tick_avg_ms", report.tick_avg_ms, budget.tick_avg_ms),
        ("tick_p99_ms", report.tick_p99_ms, budget.tick_p99_ms),
        ("ai_avg_ms", report.ai_avg_ms, budget.ai_avg_ms),
    ];
    checks
        .iter()
        .filter_map(|&(name, value, limit)| {
            let limit = limit?;
            (value > limit)
                .then(|| format!("{name} is {value:.3} ms, over its budget of {limit:.3} ms"))
        })
        .collect()
}

fn main() -> std::process::ExitCode {
    let mut size = Size::FULL;
    let mut ticks = TICKS;
    let mut budget = None;
    let mut out = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--small" => size = Size::SMALL,
            "--ticks" => ticks = args.next().and_then(|t| t.parse().ok()).expect("--ticks N"),
            "--budget" => budget = Some(args.next().expect("--budget FILE")),
            "--out" => out = Some(args.next().expect("--out FILE")),
            _ => {
                eprintln!("usage: oar-bench [--small] [--ticks N] [--budget FILE] [--out FILE]");
                return std::process::ExitCode::FAILURE;
            }
        }
    }
    let report = run(size, ticks);
    let text = ron::ser::to_string_pretty(&report, ron::ser::PrettyConfig::default())
        .expect("a report serialises");
    println!("{text}");
    if let Some(out) = out {
        std::fs::write(&out, &text).expect("the report is written");
    }
    if let Some(path) = budget {
        let budget: Budget =
            ron::from_str(&std::fs::read_to_string(&path).expect("the budget is read"))
                .expect("the budget parses");
        let over = over_budget(&report, &budget);
        for line in &over {
            eprintln!("{line}");
        }
        if !over.is_empty() {
            return std::process::ExitCode::FAILURE;
        }
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::{Budget, Report, over_budget, percentile};

    #[test]
    fn figures_over_budget_are_named_and_missing_limits_are_skipped() {
        let report = Report {
            tick_avg_ms: 3.0,
            tick_p99_ms: 9.0,
            ai_avg_ms: 1.0,
            ..Report::default()
        };
        let budget = Budget {
            tick_avg_ms: Some(4.0),
            tick_p99_ms: Some(8.0),
            ai_avg_ms: None,
        };
        let over = over_budget(&report, &budget);
        assert_eq!(over.len(), 1);
        assert!(over[0].starts_with("tick_p99_ms is 9.000"), "{over:?}");
    }

    #[test]
    fn percentiles_pick_from_the_sorted_values() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&v, 0.99), 99.0);
        assert_eq!(percentile(&v, 0.0), 1.0);
        assert_eq!(percentile(&[], 0.5), 0.0);
    }
}
