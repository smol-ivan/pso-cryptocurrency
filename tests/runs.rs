//! Storing the outcome of a run: completed with all its records, or failed.
//!
//! Tests that use PostgreSQL are `#[ignore]`; run them with `just test-db`.

mod support;

use anyhow::{Result, anyhow};
use config::Environment;
use ndarray::array;
use ndarray_rand::rand::SeedableRng;
use ndarray_rand::rand::rngs::StdRng;
use pso_cryptocurrency::domain::Dataset;
use pso_cryptocurrency::experiments::{
    InvalidRun, NewRun, ROWS_PER_INSERT, complete_run, create_experiment, create_run, fail_run,
    finish_run,
};
use pso_cryptocurrency::optimizer::pso::{
    FitnessConfig, IterationRecord, MemoryRecorder, ParticleRecord, Pso, RunResult, VelocityConfig,
    finite_or_none,
};
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Row};

use support::{FULL_TOML, batches_inserted, count_batches, load_toml};

const SWARM: usize = 5;
const ITERATIONS: usize = 4;
/// Reachable with [`dataset`]: the asset means are 0.02 / 3 and 0.01 / 3.
const TARGET: f64 = 0.004;

fn dataset() -> Dataset {
    Dataset::new(
        vec!["BTC".into(), "ETH".into()],
        vec![1_704_067_200, 1_704_153_600, 1_704_240_000],
        array![[0.01, 0.02], [-0.01, 0.03], [0.02, -0.04]],
    )
    .unwrap()
}

async fn new_experiment(pool: &PgPool) -> i64 {
    let environment = Environment::with_prefix("PSO_RUNS_TEST_UNUSED");
    let mut settings = load_toml(FULL_TOML, environment, Some("postgres://db")).unwrap();
    settings.dataset.tickers = dataset().assets;
    create_experiment(pool, "runs", None, &dataset(), &settings)
        .await
        .unwrap()
}

fn new_run(particles_recorded: bool) -> NewRun {
    NewRun {
        target_return: TARGET,
        seed: 42,
        iterations: ITERATIONS,
        particles_recorded,
    }
}

/// A real optimization of [`dataset`].
fn optimize(
    swarm: usize,
    iterations: usize,
    target: f64,
    particles: bool,
) -> (RunResult, MemoryRecorder) {
    let mut recorder = MemoryRecorder::new(particles);
    let result = Pso::new(
        FitnessConfig::default().build(),
        VelocityConfig::default().build(),
        2,
        swarm,
        dataset().returns,
        target,
        iterations,
        StdRng::seed_from_u64(42),
    )
    .optimization(&mut recorder)
    .unwrap();
    (result, recorder)
}

/// A `running` run and the outcome of its optimization, not stored yet.
async fn started_run(pool: &PgPool) -> (i64, RunResult, MemoryRecorder) {
    let experiment_id = new_experiment(pool).await;
    let run_id = create_run(pool, experiment_id, &new_run(true))
        .await
        .unwrap();
    let (result, recorder) = optimize(SWARM, ITERATIONS, TARGET, true);
    (run_id, result, recorder)
}

/// Every column of `runs` except its ids and `started_at`.
#[derive(Debug, FromRow)]
struct StoredRun {
    seed: i64,
    target_return: f64,
    status: String,
    finished: bool,
    iterations_requested: i32,
    iterations_completed: i32,
    total_evaluations: i64,
    duration_us: Option<i64>,
    stop_reason: Option<String>,
    error_message: Option<String>,
    particles_recorded: bool,
    final_fitness: Option<f64>,
    final_expected_return: Option<f64>,
    final_risk: Option<f64>,
    final_penalty: Option<f64>,
    final_shortfall: Option<f64>,
    final_feasible: Option<bool>,
    final_weights: Option<Vec<f64>>,
}

async fn stored_run(pool: &PgPool, run_id: i64) -> StoredRun {
    sqlx::query_as("SELECT *, finished_at IS NOT NULL AS finished FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// (iteration rows, particle rows) of a run.
async fn record_counts(pool: &PgPool, run_id: i64) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM run_iterations WHERE run_id = $1),
                (SELECT count(*) FROM run_particle_iterations WHERE run_id = $1)",
    )
    .bind(run_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn assert_failed_without_records(pool: &PgPool, run_id: i64, message: &str) {
    let run = stored_run(pool, run_id).await;
    assert_eq!(run.status, "failed");
    assert!(run.finished);
    let stored = run.error_message.unwrap();
    assert!(stored.contains(message), "{stored}");
    assert_eq!(run.final_fitness, None);
    assert_eq!(run.final_feasible, None);
    assert_eq!(run.final_weights, None);
    assert_eq!(record_counts(pool, run_id).await, (0, 0));
}

fn assert_same_iteration(row: &PgRow, record: &IterationRecord) {
    let number = |column: &str| row.get::<Option<f64>, _>(column);
    let count = |column: &str| row.get::<i32, _>(column) as usize;
    assert_eq!(count("iteration"), record.iter);
    for (column, value) in [
        ("gbest_fitness", record.gbest_fitness),
        ("gbest_return", record.gbest_return),
        ("gbest_risk", record.gbest_risk),
        ("gbest_shortfall", record.gbest_shortfall),
        ("gbest_penalty", record.gbest_penalty),
        ("fitness_min", record.fitness.min),
        ("fitness_p25", record.fitness.p25),
        ("fitness_median", record.fitness.median),
        ("fitness_mean", record.fitness.mean),
        ("fitness_std", record.fitness.std),
        ("fitness_p75", record.fitness.p75),
        ("fitness_max", record.fitness.max),
        ("pbest_fitness_mean", record.pbest_fitness_mean),
        ("dist_to_centroid_mean", record.dist_to_centroid_mean),
        ("pairwise_dist_mean", record.pairwise_dist_mean),
        ("velocity_norm_mean", record.velocity_norm_mean),
        ("velocity_norm_max", record.velocity_norm_max),
    ] {
        assert_eq!(number(column), finite_or_none(value), "{column}");
    }
    assert_eq!(row.get::<bool, _>("gbest_feasible"), record.gbest_feasible);
    assert_eq!(row.get::<bool, _>("gbest_improved"), record.gbest_improved);
    assert_eq!(
        row.get::<Vec<f64>, _>("gbest_position"),
        record.gbest_position
    );
    assert_eq!(
        row.get::<Vec<f64>, _>("position_std_per_dim"),
        record.position_std_per_dim
    );
    assert_eq!(count("feasible_count"), record.feasible_count);
    assert_eq!(count("pbest_improved"), record.pbest_improved);
    assert_eq!(count("non_finite_count"), record.non_finite_count);
    assert_eq!(row.get::<i64, _>("elapsed_us") as u64, record.elapsed_us);
}

fn assert_same_particle(row: &PgRow, record: &ParticleRecord) {
    assert_eq!(row.get::<i32, _>("iteration") as usize, record.iter);
    assert_eq!(
        row.get::<i32, _>("particle_id") as usize,
        record.particle_id
    );
    assert_eq!(row.get::<Vec<f64>, _>("position"), record.position);
    assert_eq!(row.get::<Vec<f64>, _>("velocity"), record.velocity);
    for (column, value) in [
        ("fitness", record.fitness),
        ("expected_return", record.expected_return),
        ("risk", record.risk),
        ("penalty", record.penalty),
        ("shortfall", record.shortfall),
        ("pbest_fitness", record.pbest_fitness),
    ] {
        assert_eq!(
            row.get::<Option<f64>, _>(column),
            finite_or_none(value),
            "{column}"
        );
    }
    assert_eq!(row.get::<bool, _>("feasible"), record.feasible);
}

/// Every stored iteration and particle equals its record in memory.
async fn assert_records_match(pool: &PgPool, run_id: i64, recorder: &MemoryRecorder) {
    let iterations =
        sqlx::query("SELECT * FROM run_iterations WHERE run_id = $1 ORDER BY iteration")
            .bind(run_id)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(iterations.len(), recorder.iterations.len());
    for (row, record) in iterations.iter().zip(&recorder.iterations) {
        assert_same_iteration(row, record);
    }

    let particles = sqlx::query(
        "SELECT * FROM run_particle_iterations WHERE run_id = $1 ORDER BY iteration, particle_id",
    )
    .bind(run_id)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(particles.len(), recorder.particles.len());
    for (row, record) in particles.iter().zip(&recorder.particles) {
        assert_same_particle(row, record);
    }
}

fn invalid_run(error: &anyhow::Error) -> Option<&InvalidRun> {
    error.downcast_ref::<InvalidRun>()
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn completed_run_is_read_back_as_it_was_in_memory(pool: PgPool) {
    let experiment_id = new_experiment(&pool).await;
    for (seed, particles) in [(1, true), (2, false)] {
        let new_run = NewRun {
            seed,
            ..new_run(particles)
        };
        let run_id = create_run(&pool, experiment_id, &new_run).await.unwrap();
        // Committed before the optimization: visible from any connection.
        let run = stored_run(&pool, run_id).await;
        assert_eq!((run.status.as_str(), run.finished), ("running", false));

        let (result, recorder) = optimize(SWARM, ITERATIONS, TARGET, particles);
        let result = finish_run(&pool, run_id, Ok(result), &recorder)
            .await
            .unwrap();

        let run = stored_run(&pool, run_id).await;
        let eval = &result.best.eval;
        assert_eq!(run.status, "completed");
        assert!(run.finished);
        assert_eq!(run.seed as u64, seed);
        assert_eq!(run.target_return, TARGET);
        assert_eq!(run.iterations_requested as usize, ITERATIONS);
        assert_eq!(run.iterations_completed as usize, ITERATIONS);
        assert_eq!(run.total_evaluations as usize, SWARM * ITERATIONS);
        assert_eq!(run.duration_us, Some(result.duration.as_micros() as i64));
        assert_eq!(run.stop_reason.as_deref(), Some("max_iterations"));
        assert_eq!(run.error_message, None);
        assert_eq!(run.particles_recorded, particles);
        assert_eq!(run.final_fitness, Some(eval.fitness));
        assert_eq!(run.final_expected_return, Some(eval.expected_return));
        assert_eq!(run.final_risk, Some(eval.risk));
        assert_eq!(run.final_penalty, Some(eval.penalty));
        assert_eq!(run.final_shortfall, Some(eval.shortfall));
        assert_eq!(run.final_feasible, Some(eval.feasible));
        assert_eq!(run.final_weights, Some(result.best.weights.to_vec()));

        assert_eq!(!recorder.particles.is_empty(), particles);
        assert_records_match(&pool, run_id, &recorder).await;
    }
}

/// Missing the target is a valid result, not an execution failure.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn run_that_misses_the_target_is_completed_and_infeasible(pool: PgPool) {
    let experiment_id = new_experiment(&pool).await;
    // No portfolio reaches it: it is above every asset mean.
    let target_return = 0.5;
    let new_run = NewRun {
        target_return,
        ..new_run(true)
    };
    let run_id = create_run(&pool, experiment_id, &new_run).await.unwrap();
    let (result, recorder) = optimize(SWARM, ITERATIONS, target_return, true);

    finish_run(&pool, run_id, Ok(result), &recorder)
        .await
        .unwrap();

    let run = stored_run(&pool, run_id).await;
    assert_eq!(run.status, "completed");
    assert_eq!(run.final_feasible, Some(false));
    assert!(run.final_shortfall.unwrap() > 0.0);
    assert_eq!(run.error_message, None);
    assert_records_match(&pool, run_id, &recorder).await;
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn particles_are_stored_in_several_batches(pool: PgPool) {
    count_batches(&pool, "run_particle_iterations").await;
    let experiment_id = new_experiment(&pool).await;
    let (swarm, iterations) = (30, 2 * ROWS_PER_INSERT / 30 + 1);
    let new_run = NewRun {
        iterations,
        ..new_run(true)
    };
    let run_id = create_run(&pool, experiment_id, &new_run).await.unwrap();
    let (result, recorder) = optimize(swarm, iterations, TARGET, true);

    finish_run(&pool, run_id, Ok(result), &recorder)
        .await
        .unwrap();

    assert_eq!(batches_inserted(&pool).await, 3);
    assert_records_match(&pool, run_id, &recorder).await;
}

/// PostgreSQL rejects a particle of the second batch, when the iterations and
/// the first batch are already in.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn database_failure_marks_the_run_failed_and_allows_a_retry(pool: PgPool) {
    count_batches(&pool, "run_particle_iterations").await;
    let experiment_id = new_experiment(&pool).await;
    let (swarm, iterations) = (30, 2 * ROWS_PER_INSERT / 30 + 1);
    let new_run = NewRun {
        iterations,
        ..new_run(true)
    };
    let run_id = create_run(&pool, experiment_id, &new_run).await.unwrap();
    let (result, recorder) = optimize(swarm, iterations, TARGET, true);
    // The first iteration that lies entirely in the second batch.
    let rejected = recorder.particles[ROWS_PER_INSERT].iter + 1;
    sqlx::raw_sql(&format!(
        "ALTER TABLE run_particle_iterations
         ADD CONSTRAINT forced_failure CHECK (iteration <> {rejected})"
    ))
    .execute(&pool)
    .await
    .unwrap();

    let error = finish_run(&pool, run_id, Ok(result), &recorder)
        .await
        .unwrap_err();

    let constraint = error
        .downcast_ref::<sqlx::Error>()
        .and_then(|error| error.as_database_error())
        .and_then(|error| error.constraint());
    assert_eq!(constraint, Some("forced_failure"), "{error:?}");
    assert_eq!(batches_inserted(&pool).await, 1);
    assert_failed_without_records(&pool, run_id, "forced_failure").await;

    // The same (experiment, target, seed) can run again; the failure is kept.
    sqlx::raw_sql("ALTER TABLE run_particle_iterations DROP CONSTRAINT forced_failure")
        .execute(&pool)
        .await
        .unwrap();
    let retry_id = create_run(&pool, experiment_id, &new_run).await.unwrap();
    let (result, recorder) = optimize(swarm, iterations, TARGET, true);
    finish_run(&pool, retry_id, Ok(result), &recorder)
        .await
        .unwrap();
    assert_eq!(stored_run(&pool, retry_id).await.status, "completed");
    assert_eq!(stored_run(&pool, run_id).await.status, "failed");
}

/// The whole error chain is stored, and the original error is returned.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn failed_optimization_marks_the_run_failed(pool: PgPool) {
    let (run_id, _, recorder) = started_run(&pool).await;
    let outcome: Result<RunResult> = Err(anyhow!("root cause").context("optimization failed"));

    let error = finish_run(&pool, run_id, outcome, &recorder)
        .await
        .unwrap_err();

    assert_eq!(format!("{error:#}"), "optimization failed: root cause");
    assert_failed_without_records(&pool, run_id, "optimization failed: root cause").await;
}

/// In iteration and particle statistics, NULL means "not finite".
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn non_finite_statistics_are_stored_as_null(pool: PgPool) {
    let (run_id, result, mut recorder) = started_run(&pool).await;
    let iteration = &mut recorder.iterations[0];
    for value in [
        &mut iteration.gbest_fitness,
        &mut iteration.gbest_return,
        &mut iteration.gbest_risk,
        &mut iteration.gbest_shortfall,
        &mut iteration.gbest_penalty,
        &mut iteration.fitness.min,
        &mut iteration.fitness.p25,
        &mut iteration.fitness.median,
        &mut iteration.fitness.mean,
        &mut iteration.fitness.std,
        &mut iteration.fitness.p75,
        &mut iteration.fitness.max,
        &mut iteration.pbest_fitness_mean,
    ] {
        *value = f64::NAN;
    }
    let particle = &mut recorder.particles[0];
    for value in [
        &mut particle.fitness,
        &mut particle.expected_return,
        &mut particle.risk,
        &mut particle.penalty,
        &mut particle.shortfall,
        &mut particle.pbest_fitness,
    ] {
        *value = f64::INFINITY;
    }

    finish_run(&pool, run_id, Ok(result), &recorder)
        .await
        .unwrap();

    assert_eq!(stored_run(&pool, run_id).await.status, "completed");
    assert_records_match(&pool, run_id, &recorder).await;
    let nulls: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM run_iterations
                 WHERE num_nulls(gbest_fitness, gbest_return, gbest_risk, gbest_shortfall,
                                 gbest_penalty, fitness_min, fitness_p25, fitness_median,
                                 fitness_mean, fitness_std, fitness_p75, fitness_max,
                                 pbest_fitness_mean) = 13),
                (SELECT count(*) FROM run_particle_iterations
                 WHERE num_nulls(fitness, expected_return, risk, penalty, shortfall,
                                 pbest_fitness) = 6)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(nulls, (1, 1));
}

/// Finishes a run after breaking its outcome, and expects a typed error and a
/// failed run without records.
async fn assert_outcome_rejected(
    pool: &PgPool,
    break_outcome: impl Fn(&mut RunResult, &mut MemoryRecorder),
    expected: InvalidRun,
) {
    let (run_id, mut result, mut recorder) = started_run(pool).await;
    break_outcome(&mut result, &mut recorder);
    let error = finish_run(pool, run_id, Ok(result), &recorder)
        .await
        .unwrap_err();
    assert_eq!(invalid_run(&error), Some(&expected), "{error:?}");
    assert_failed_without_records(pool, run_id, &expected.to_string()).await;
}

/// The final result never becomes NULL: a non-finite value fails the run.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn non_finite_final_result_fails_the_run(pool: PgPool) {
    type Break = fn(&mut RunResult, f64);
    let cases: [(&'static str, Break); 6] = [
        ("fitness", |result, value| result.best.eval.fitness = value),
        ("expected return", |result, value| {
            result.best.eval.expected_return = value
        }),
        ("risk", |result, value| result.best.eval.risk = value),
        ("penalty", |result, value| result.best.eval.penalty = value),
        ("shortfall", |result, value| {
            result.best.eval.shortfall = value
        }),
        ("weights", |result, value| result.best.weights[1] = value),
    ];
    for (field, set) in cases {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_outcome_rejected(
                &pool,
                |result, _| set(result, value),
                InvalidRun::NonFiniteResult { field },
            )
            .await;
        }
    }
}

/// Columns that do not accept NULL never receive NaN or infinity either.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn non_finite_value_in_a_not_null_column_fails_the_run(pool: PgPool) {
    type Break = fn(&mut MemoryRecorder);
    let cases: [(&'static str, Break); 8] = [
        ("gbest_position", |r| {
            r.iterations[2].gbest_position[0] = f64::NAN
        }),
        ("dist_to_centroid_mean", |r| {
            r.iterations[2].dist_to_centroid_mean = f64::NAN
        }),
        ("pairwise_dist_mean", |r| {
            r.iterations[2].pairwise_dist_mean = f64::NAN
        }),
        ("position_std_per_dim", |r| {
            r.iterations[2].position_std_per_dim[1] = f64::NAN
        }),
        ("velocity_norm_mean", |r| {
            r.iterations[2].velocity_norm_mean = f64::INFINITY
        }),
        ("velocity_norm_max", |r| {
            r.iterations[2].velocity_norm_max = f64::INFINITY
        }),
        ("position", |r| {
            r.particles[2 * SWARM].position[0] = f64::NAN
        }),
        ("velocity", |r| {
            r.particles[2 * SWARM].velocity[0] = f64::INFINITY
        }),
    ];
    for (field, set) in cases {
        assert_outcome_rejected(
            &pool,
            |_, recorder| set(recorder),
            InvalidRun::NonFiniteRecord {
                iteration: 2,
                field,
            },
        )
        .await;
    }
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn outcome_that_does_not_match_its_records_fails_the_run(pool: PgPool) {
    assert_outcome_rejected(
        &pool,
        |_, recorder| {
            recorder.iterations.pop();
        },
        InvalidRun::IterationCountMismatch {
            executed: ITERATIONS,
            recorded: ITERATIONS - 1,
        },
    )
    .await;
    assert_outcome_rejected(
        &pool,
        |_, recorder| {
            recorder.particles.pop();
        },
        InvalidRun::ParticleCountMismatch {
            expected: SWARM * ITERATIONS,
            recorded: SWARM * ITERATIONS - 1,
        },
    )
    .await;
    assert_outcome_rejected(
        &pool,
        |result, _| result.best.weights = array![0.5, 0.25, 0.25],
        InvalidRun::WeightCountMismatch {
            weights: 3,
            assets: 2,
        },
    )
    .await;
}

/// `runs.particles_recorded = false` must mean that there are no particles.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn unannounced_particles_fail_the_run(pool: PgPool) {
    let experiment_id = new_experiment(&pool).await;
    let run_id = create_run(&pool, experiment_id, &new_run(false))
        .await
        .unwrap();
    let (result, recorder) = optimize(SWARM, ITERATIONS, TARGET, true);

    let error = finish_run(&pool, run_id, Ok(result), &recorder)
        .await
        .unwrap_err();

    assert_eq!(
        invalid_run(&error),
        Some(&InvalidRun::ParticleCountMismatch {
            expected: 0,
            recorded: SWARM * ITERATIONS,
        })
    );
    assert_eq!(stored_run(&pool, run_id).await.status, "failed");
}

/// A finished run is final: neither completed again nor turned into failed.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn only_running_runs_can_be_finished(pool: PgPool) {
    let (completed, result, recorder) = started_run(&pool).await;
    complete_run(&pool, completed, &result, &recorder)
        .await
        .unwrap();
    let (failed, _, _) = started_run(&pool).await;
    fail_run(&pool, failed, &anyhow!("first failure"))
        .await
        .unwrap();
    let missing = failed + 1_000;

    for (run_id, status) in [
        (completed, Some("completed")),
        (failed, Some("failed")),
        (missing, None),
    ] {
        let expected = InvalidRun::NotRunning {
            run_id,
            status: status.map(str::to_owned),
        };
        let error = complete_run(&pool, run_id, &result, &recorder)
            .await
            .unwrap_err();
        assert_eq!(invalid_run(&error), Some(&expected), "{error:?}");
        let error = fail_run(&pool, run_id, &anyhow!("second failure"))
            .await
            .unwrap_err();
        assert_eq!(invalid_run(&error), Some(&expected), "{error:?}");
    }

    assert_records_match(&pool, completed, &recorder).await;
    assert_eq!(stored_run(&pool, completed).await.error_message, None);
    assert_failed_without_records(&pool, failed, "first failure").await;
}

/// If the failure cannot be recorded either, both errors are reported.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn reports_both_errors_when_the_failure_cannot_be_recorded(pool: PgPool) {
    let (run_id, _, recorder) = started_run(&pool).await;
    sqlx::raw_sql("ALTER TABLE runs ADD CONSTRAINT never_failed CHECK (status <> 'failed')")
        .execute(&pool)
        .await
        .unwrap();

    let error = finish_run(&pool, run_id, Err(anyhow!("original error")), &recorder)
        .await
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(
        message.contains("original error") && message.contains("never_failed"),
        "{message}"
    );
    assert_eq!(stored_run(&pool, run_id).await.status, "running");
}

/// Rejected before using the database: nothing listens at the pool's address.
#[tokio::test]
async fn create_run_rejects_unstorable_seeds_and_targets() {
    let pool = PgPool::connect_lazy("postgres://unused").unwrap();
    let seed = i64::MAX as u64 + 1;
    let mut cases = vec![(
        NewRun {
            seed,
            ..new_run(true)
        },
        InvalidRun::SeedTooLarge { seed },
    )];
    for target_return in [f64::NAN, f64::INFINITY] {
        cases.push((
            NewRun {
                target_return,
                ..new_run(true)
            },
            InvalidRun::NonFiniteTarget,
        ));
    }
    for (run, expected) in cases {
        let error = create_run(&pool, 1, &run).await.unwrap_err();
        assert_eq!(invalid_run(&error), Some(&expected), "{error:?}");
    }
}
