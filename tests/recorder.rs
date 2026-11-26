mod support;

use ndarray_rand::rand::SeedableRng;
use ndarray_rand::rand::rngs::StdRng;
use pso_cryptocurrency::optimizer::pso::{
    FitnessConfig, InertiaM, InertiaParams, MemoryRecorder, NoopRecorder, Pso, StopReason, Summary,
    finite_or_none,
};

use support::{TARGET, sample_returns};

#[test]
fn summary_matches_hand_computation() {
    let s = Summary::of(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_eq!(s.min, 1.0);
    assert_eq!(s.median, 3.0);
    assert_eq!(s.max, 5.0);
    assert_eq!(s.mean, 3.0);
    assert!((s.p25 - 2.0).abs() < 1e-12);
    assert!((s.p75 - 4.0).abs() < 1e-12);
    // population std of 1..5 is sqrt(2)
    assert!((s.std - 2f64.sqrt()).abs() < 1e-12);
}

#[test]
fn summary_of_empty_is_nan() {
    assert!(Summary::of(&[]).mean.is_nan());
}

#[test]
fn finite_or_none_maps_only_non_finite_values_to_none() {
    assert_eq!(finite_or_none(1.5), Some(1.5));
    assert_eq!(finite_or_none(f64::NAN), None);
    assert_eq!(finite_or_none(f64::INFINITY), None);
    assert_eq!(finite_or_none(f64::NEG_INFINITY), None);
}

fn make_pso() -> Pso {
    Pso::new(
        FitnessConfig::default().build(),
        Box::new(InertiaM::new(InertiaParams::default())),
        3,
        4,
        sample_returns(),
        TARGET,
        6,
        StdRng::seed_from_u64(7),
    )
}

/// One iteration row per iteration and one particle row per particle and iteration,
/// and the last row agrees with the returned result.
#[test]
fn recorder_captures_each_iteration_and_particle() {
    let mut recorder = MemoryRecorder::new(true);

    let result = make_pso().optimization(&mut recorder).unwrap();

    assert_eq!(result.iterations_run, 6);
    assert_eq!(result.total_evals, 24);
    assert_eq!(result.stop_reason, StopReason::MaxIterations);
    assert_eq!(recorder.iterations.len(), 6);
    assert_eq!(recorder.particles.len(), 24);
    assert_eq!(recorder.iterations[0].iter, 0);
    assert_eq!(recorder.iterations[5].iter, 5);
    assert_eq!(recorder.particles[0].iter, 0);
    assert_eq!(recorder.particles[23].iter, 5);
    assert_eq!(
        recorder.particles[0].shortfall,
        (TARGET - recorder.particles[0].expected_return).max(0.0)
    );
    let last = recorder.iterations.last().unwrap();
    assert_eq!(last.gbest_fitness, result.best.best_eval.fitness);
    assert_eq!(last.gbest_shortfall, result.best.best_eval.shortfall);
    assert_eq!(last.gbest_penalty, result.best.best_eval.penalty);
    assert_eq!(last.gbest_feasible, result.best.best_eval.feasible);
}

/// Recording must observe the run without changing it.
#[test]
fn memory_and_noop_recorders_preserve_the_same_best_fitness() {
    let memory_result = make_pso()
        .optimization(&mut MemoryRecorder::new(true))
        .unwrap();
    let noop_result = make_pso().optimization(&mut NoopRecorder).unwrap();

    assert_eq!(
        memory_result.best.best_eval.fitness,
        noop_result.best.best_eval.fitness
    );
}

/// Every recorded position satisfies the long-only, fully invested constraints.
#[test]
fn recorded_positions_are_long_only_and_fully_invested() {
    let mut recorder = MemoryRecorder::new(true);
    make_pso().optimization(&mut recorder).unwrap();

    for record in &recorder.particles {
        assert!(record.position.iter().all(|&w| w >= 0.0));
        assert!((record.position.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }
}
