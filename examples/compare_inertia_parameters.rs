//! Diagnostic for review item B11: previous vs. proposed PSO parameters.
//!
//! ```sh
//! cargo run --release --example compare_inertia_parameters
//! ```
//!
//! It is **not** a tuning tool. The proposed values are adopted because they
//! have a source; this only checks that they do not clearly fail on a problem
//! like ours. "Clearly fail" was fixed before looking at any result: at some
//! target, a lower feasibility rate, or a mean gap more than 5 percentage
//! points larger than with the previous values.
//!
//! Both configurations use the same synthetic returns, seeds, targets, swarm
//! size, and iterations. Everything is seeded, so the output is reproducible.

use std::thread;

use ndarray::{Array2, Axis};
use ndarray_rand::rand::SeedableRng;
use ndarray_rand::rand::rngs::StdRng;
use ndarray_rand::rand_distr::{Distribution, StandardNormal};
use pso_cryptocurrency::optimizer::pso::{
    FitnessConfig, InertiaParams, MemoryRecorder, Pso, RunResult, VelocityConfig,
};

const ASSETS: usize = 10;
const DAYS: usize = 730;
const SEEDS: u64 = 30;
const SWARM: usize = 50;
const ITERATIONS: usize = 100;

const PREVIOUS: InertiaParams = InertiaParams {
    c1: 0.5,
    c2: 0.9,
    inertia: 0.8,
};
const PROPOSED: InertiaParams = InertiaParams {
    c1: 1.49618,
    c2: 1.49618,
    inertia: 0.72984,
};

/// Daily returns with a common market factor. Volatility and mean grow with
/// the asset index, so risk and return conflict as in real portfolios.
fn synthetic_returns() -> Array2<f64> {
    let mut rng = StdRng::seed_from_u64(20_261_224);
    let mut normal = || -> f64 { StandardNormal.sample(&mut rng) };
    let mut returns = Array2::zeros((DAYS, ASSETS));
    for mut day in returns.rows_mut() {
        let market = 0.025 * normal();
        for (asset, value) in day.iter_mut().enumerate() {
            let level = asset as f64 / (ASSETS - 1) as f64;
            let mean = 0.0005 + 0.0025 * level;
            let beta = 0.6 + 0.8 * level;
            let own_volatility = 0.015 + 0.030 * level;
            *value = mean + beta * market + own_volatility * normal();
        }
    }
    returns
}

struct Outcome {
    result: RunResult,
    last_improvement: usize,
}

fn run(
    returns: &Array2<f64>,
    params: &InertiaParams,
    target: f64,
    seed: u64,
    swarm: usize,
    iterations: usize,
) -> Outcome {
    let mut recorder = MemoryRecorder::new(false);
    let result = Pso::new(
        FitnessConfig::default().build(),
        VelocityConfig::Inertia(params.clone()).build(),
        ASSETS,
        swarm,
        returns.clone(),
        target,
        iterations,
        StdRng::seed_from_u64(seed),
    )
    .optimization(&mut recorder)
    .expect("synthetic data gives finite fitness");
    let last_improvement = recorder
        .iterations
        .iter()
        .rev()
        .find(|record| record.gbest_improved)
        .map_or(0, |record| record.iter);
    Outcome {
        result,
        last_improvement,
    }
}

/// Best solution of long runs with both configurations, so that the reference
/// favors neither.
fn reference(returns: &Array2<f64>, target: f64) -> RunResult {
    thread::scope(|scope| {
        let handles: Vec<_> = [&PREVIOUS, &PROPOSED]
            .into_iter()
            .flat_map(|params| (1_000..1_002).map(move |seed| (params, seed)))
            .map(|(params, seed)| {
                scope.spawn(move || run(returns, params, target, seed, 200, 1_000).result)
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .min_by(|a, b| a.best.eval.fitness.total_cmp(&b.best.eval.fitness))
            .unwrap()
    })
}

fn main() {
    let returns = synthetic_returns();
    let means = returns.mean_axis(Axis(0)).unwrap();
    let lowest = means.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = means.iter().copied().fold(f64::NEG_INFINITY, f64::max);

    // The lowest asset mean never binds: its solution is the minimum-variance
    // portfolio, where the useful range of targets starts.
    let minimum_variance = reference(&returns, lowest);
    let start = minimum_variance.best.eval.expected_return;
    let targets = [
        ("loose", lowest),
        ("middle", start + 0.50 * (highest - start)),
        ("near max", start + 0.95 * (highest - start)),
    ];
    println!("asset means: {lowest:.6} to {highest:.6}; minimum-variance return: {start:.6}");
    println!(
        "{:<9} {:>9} {:<9} {:>8} {:>12} {:>10} {:>10} {:>10} {:>10} {:>9}",
        "target",
        "value",
        "params",
        "feasible",
        "mean fitness",
        "std",
        "mean gap %",
        "max gap %",
        "last impr.",
        "wins"
    );

    for (label, target) in targets {
        let mut best = reference(&returns, target).best.eval.fitness;
        let outcomes = [PREVIOUS, PROPOSED].map(|params| {
            thread::scope(|scope| {
                let handles: Vec<_> = (0..SEEDS)
                    .map(|seed| {
                        let (returns, params) = (&returns, &params);
                        scope.spawn(move || run(returns, params, target, seed, SWARM, ITERATIONS))
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|handle| handle.join().unwrap())
                    .collect::<Vec<_>>()
            })
        });
        let fitness = outcomes.each_ref().map(|runs| {
            runs.iter()
                .map(|run| run.result.best.eval.fitness)
                .collect::<Vec<f64>>()
        });
        best = fitness.iter().flatten().copied().fold(best, f64::min);

        for (index, name) in ["previous", "proposed"].into_iter().enumerate() {
            let (runs, values) = (&outcomes[index], &fitness[index]);
            let n = runs.len() as f64;
            let mean = values.iter().sum::<f64>() / n;
            let std = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
            let worst = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let feasible = runs.iter().filter(|r| r.result.best.eval.feasible).count();
            let last = runs.iter().map(|r| r.last_improvement as f64).sum::<f64>() / n;
            // Same seed, same starting swarm: compare the runs in pairs.
            let wins = values
                .iter()
                .zip(&fitness[1 - index])
                .filter(|(mine, other)| mine < other)
                .count();
            println!(
                "{label:<9} {target:>9.6} {name:<9} {feasible:>5}/{SEEDS} {mean:>12.5e} {std:>10.2e} {:>10.4} {:>10.4} {last:>10.1} {wins:>6}/{SEEDS}",
                100.0 * (mean / best - 1.0),
                100.0 * (worst / best - 1.0),
            );
        }
    }
}
