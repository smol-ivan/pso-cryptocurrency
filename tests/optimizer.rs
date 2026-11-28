mod support;

use ndarray::{Array2, Axis, array};
use ndarray_rand::rand::SeedableRng;
use ndarray_rand::rand::rngs::StdRng;
use pso_cryptocurrency::domain::{Evaluation, Weights};
use pso_cryptocurrency::optimizer::pso::{
    FitnessConfig, FitnessFunction, InertiaM, InertiaParams, MemoryRecorder, NoopRecorder, Pso,
    VelocityConfig,
};

use support::{TARGET, sample_returns};

struct AlwaysNan;

impl FitnessFunction for AlwaysNan {
    fn get_fitness(&self, _: &Weights, _: &Array2<f64>, _: f64) -> Evaluation {
        Evaluation {
            fitness: f64::NAN,
            expected_return: f64::NAN,
            risk: f64::NAN,
            penalty: f64::NAN,
            shortfall: f64::NAN,
            feasible: false,
        }
    }

    fn name(&self) -> &'static str {
        "always_nan"
    }

    fn params(&self) -> serde_json::Value {
        serde_json::json!({})
    }
}

fn default_pso(returns: Array2<f64>, target: f64, iterations: usize, seed: u64) -> Pso {
    let dimensions = returns.ncols();
    Pso::new(
        FitnessConfig::default().build(),
        VelocityConfig::default().build(),
        dimensions,
        30,
        returns,
        target,
        iterations,
        StdRng::seed_from_u64(seed),
    )
}

/// Same seed, configuration, and data give an identical run, record by record.
#[test]
fn same_seed_reproduces_the_whole_run() {
    let run = || {
        let mut recorder = MemoryRecorder::new(true);
        let result = default_pso(sample_returns(), TARGET, 20, 11)
            .optimization(&mut recorder)
            .unwrap();
        let positions: Vec<Vec<f64>> = recorder.particles.into_iter().map(|p| p.position).collect();
        (result.best.weights, result.best.eval, positions)
    };

    assert_eq!(run(), run());
}

/// With a non-binding target, the problem is the global minimum-variance
/// portfolio, which has a closed form for two assets:
///
/// $$w_1 = \frac{\sigma_2^2 - \sigma_{12}}{\sigma_1^2 + \sigma_2^2 - 2\sigma_{12}}$$
///
/// This checks the whole optimizer against an independent analytic answer.
#[test]
fn converges_to_analytic_minimum_variance_for_two_assets() {
    let returns = array![
        [0.01, 0.03],
        [-0.02, 0.01],
        [0.015, -0.04],
        [0.0, 0.05],
        [0.02, -0.01],
        [-0.01, 0.02],
    ];
    let mean = returns.mean_axis(Axis(0)).unwrap();
    let centered = &returns - &mean;
    let cov = centered.t().dot(&centered) / returns.nrows() as f64;
    let analytic_w1 = (cov[[1, 1]] - cov[[0, 1]]) / (cov[[0, 0]] + cov[[1, 1]] - 2.0 * cov[[0, 1]]);

    for seed in [1, 2, 3] {
        // A target below every asset mean never binds.
        let result = default_pso(returns.clone(), -1.0, 200, seed)
            .optimization(&mut NoopRecorder)
            .unwrap();

        assert!(result.best.eval.feasible);
        assert!(
            (result.best.weights[0] - analytic_w1).abs() < 1e-4,
            "seed {seed}: pso {} vs analytic {analytic_w1}",
            result.best.weights[0]
        );
    }
}

/// A run whose global best never becomes finite is an error, not a result.
#[test]
fn optimization_rejects_non_finite_global_best() {
    let mut pso = Pso::new(
        Box::new(AlwaysNan),
        Box::new(InertiaM::new(InertiaParams::default())),
        2,
        2,
        array![[0.01, 0.02], [0.03, -0.02]],
        TARGET,
        3,
        StdRng::seed_from_u64(7),
    );

    let error = pso.optimization(&mut NoopRecorder).unwrap_err();

    assert!(error.to_string().contains("3 iterations"));
}

/// The reported weights and evaluation describe the same portfolio:
/// evaluating `best.weights` again reproduces `best.eval` exactly.
/// This is what `runs.final_weights` and `runs.final_*` will store.
#[test]
fn best_solution_weights_match_its_evaluation() {
    let result = default_pso(sample_returns(), TARGET, 20, 11)
        .optimization(&mut NoopRecorder)
        .unwrap();

    let reevaluated = FitnessConfig::default().build().get_fitness(
        &result.best.weights,
        &sample_returns(),
        TARGET,
    );

    assert_eq!(reevaluated, result.best.eval);
}

/// Initial positions are uniform over the simplex (Dirichlet(1)).
///
/// For Dirichlet(1) in $n$ dimensions, each weight has mean $1/n$ and the
/// largest weight has mean $H_n / n$ ($H_n$ = harmonic number): about 0.180
/// for $n = 20$. Normalized $U(0,1)$ draws give about 0.097 instead, so this
/// test fails if the initialization is biased toward equal weights again.
#[test]
fn initial_positions_are_uniform_over_the_simplex() {
    let n = 20;
    let swarm_size = 1500;
    let mut pso = Pso::new(
        FitnessConfig::default().build(),
        VelocityConfig::default().build(),
        n,
        swarm_size,
        Array2::zeros((3, n)),
        0.0,
        1,
        StdRng::seed_from_u64(5),
    );
    let mut recorder = MemoryRecorder::new(true);
    pso.optimization(&mut recorder).unwrap();

    // Iteration 0 snapshots are taken before any movement: initial positions.
    let initial: Vec<&Vec<f64>> = recorder.particles.iter().map(|p| &p.position).collect();
    assert_eq!(initial.len(), swarm_size);

    let mean_max = initial
        .iter()
        .map(|w| w.iter().copied().fold(0.0, f64::max))
        .sum::<f64>()
        / swarm_size as f64;
    let harmonic: f64 = (1..=n).map(|k| 1.0 / k as f64).sum();
    assert!(
        (mean_max - harmonic / n as f64).abs() < 0.005,
        "mean largest weight {mean_max}, expected {}",
        harmonic / n as f64
    );

    for asset in 0..n {
        let mean = initial.iter().map(|w| w[asset]).sum::<f64>() / swarm_size as f64;
        assert!(
            (mean - 1.0 / n as f64).abs() < 0.005,
            "asset {asset}: {mean}"
        );
    }
}
