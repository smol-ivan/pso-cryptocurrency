//! PostgreSQL repository for the runs of an experiment.
//!
//! Lifecycle of a run (see "Run lifecycle" in `docs/PROJECT_CONTEXT.md`):
//!
//! 1. [`create_run`] stores it as `running`, before the optimization starts.
//! 2. The optimization runs with no open transaction.
//! 3. [`finish_run`] stores the outcome: `completed` with all its records, or
//!    `failed` with the error message and no records.
//!
//! `completed` means that the run executed correctly, **not** that its
//! portfolio reaches the target return: that is `runs.final_feasible`.

use std::fmt;

use anyhow::{Context, Result, ensure};
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder};

use super::repository::ROWS_PER_INSERT;
use crate::optimizer::pso::{
    IterationRecord, MemoryRecorder, ParticleRecord, RunResult, finite_or_none,
};

/// What identifies a run inside its experiment, known before it starts.
#[derive(Debug, Clone, PartialEq)]
pub struct NewRun {
    /// Minimum expected return, per period.
    pub target_return: f64,
    /// Seed of the random number generator.
    pub seed: u64,
    /// Iterations the optimization is asked to execute.
    pub iterations: usize,
    /// Whether every particle will be stored at every iteration.
    pub particles_recorded: bool,
}

/// Why a run, or its outcome, cannot be stored as requested.
///
/// It is returned inside an [`anyhow::Error`]; recover it with
/// `error.downcast_ref::<InvalidRun>()`.
#[derive(Debug, Clone, PartialEq)]
pub enum InvalidRun {
    /// PostgreSQL has no unsigned integers: the seed must fit in an `i64`.
    SeedTooLarge { seed: u64 },

    /// The target return is NaN or infinite.
    NonFiniteTarget,

    /// Only a `running` run can be completed or marked as failed. `status` is
    /// `None` when the run does not exist.
    NotRunning { run_id: i64, status: Option<String> },

    /// The recorder does not hold one record per executed iteration.
    IterationCountMismatch { executed: usize, recorded: usize },

    /// The recorder does not hold one record per evaluation, or it holds
    /// particles for a run created with `particles_recorded = false`.
    ParticleCountMismatch { expected: usize, recorded: usize },

    /// The final portfolio does not have one weight per experiment asset.
    WeightCountMismatch { weights: usize, assets: usize },

    /// A value of the final result is NaN or infinite.
    NonFiniteResult { field: &'static str },

    /// A recorded value is NaN or infinite, and its column does not accept
    /// `NULL`.
    NonFiniteRecord {
        iteration: usize,
        field: &'static str,
    },
}

impl fmt::Display for InvalidRun {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SeedTooLarge { seed } => {
                write!(formatter, "seed {seed} is greater than {}", i64::MAX)
            }
            Self::NonFiniteTarget => write!(formatter, "target return is not finite"),
            Self::NotRunning {
                run_id,
                status: Some(status),
            } => write!(formatter, "run {run_id} is {status}, not running"),
            Self::NotRunning {
                run_id,
                status: None,
            } => write!(formatter, "run {run_id} does not exist"),
            Self::IterationCountMismatch { executed, recorded } => write!(
                formatter,
                "run executed {executed} iterations but {recorded} were recorded"
            ),
            Self::ParticleCountMismatch { expected, recorded } => write!(
                formatter,
                "expected {expected} particle records, found {recorded}"
            ),
            Self::WeightCountMismatch { weights, assets } => write!(
                formatter,
                "final portfolio has {weights} weights but the experiment has {assets} assets"
            ),
            Self::NonFiniteResult { field } => {
                write!(formatter, "final {field} is not finite")
            }
            Self::NonFiniteRecord { iteration, field } => write!(
                formatter,
                "{field} recorded at iteration {iteration} is not finite"
            ),
        }
    }
}

impl std::error::Error for InvalidRun {}

/// Stores a run as `running` and returns its id.
///
/// It is committed before returning, so the run leaves a trace even if the
/// process dies during the optimization.
///
/// # Errors
///
/// Returns an error if:
/// - The seed or the target return cannot be stored ([`InvalidRun`]); the
///   database is not used.
/// - The experiment already has a running or completed run with the same target
///   and seed (index `runs_unique_active`); failed ones do not count.
/// - Any other database constraint or operation fails.
pub async fn create_run(pool: &PgPool, experiment_id: i64, run: &NewRun) -> Result<i64> {
    let seed = i64::try_from(run.seed).map_err(|_| InvalidRun::SeedTooLarge { seed: run.seed })?;
    ensure!(run.target_return.is_finite(), InvalidRun::NonFiniteTarget);

    sqlx::query_scalar(
        "INSERT INTO runs
            (experiment_id, seed, target_return, iterations_requested, particles_recorded)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(experiment_id)
    .bind(seed)
    .bind(run.target_return)
    .bind(run.iterations as i64)
    .bind(run.particles_recorded)
    .fetch_one(pool)
    .await
    .context("failed to insert the run")
}

/// Stores the outcome of an optimization and passes its result on.
///
/// `Ok` outcomes are stored with [`complete_run`]. If the optimization failed,
/// or storing its result fails, the run is marked with [`fail_run`].
///
/// A result that misses the target return is still a completed run: `failed`
/// is only for execution, validation, and database errors.
///
/// # Errors
///
/// Returns the original error of the optimization or of [`complete_run`]. If
/// the run could not be marked as failed either, that second error is added as
/// context and the run stays `running`.
pub async fn finish_run(
    pool: &PgPool,
    run_id: i64,
    outcome: Result<RunResult>,
    recorder: &MemoryRecorder,
) -> Result<RunResult> {
    let error = match outcome {
        Ok(result) => match complete_run(pool, run_id, &result, recorder).await {
            Ok(()) => return Ok(result),
            Err(error) => error,
        },
        Err(error) => error,
    };
    match fail_run(pool, run_id, &error).await {
        Ok(()) => Err(error),
        Err(fail_error) => Err(error.context(format!(
            "run {run_id} could not be marked as failed ({fail_error:#})"
        ))),
    }
}

/// Stores every record of a run and marks it `completed`, in one transaction.
///
/// On error nothing is stored and the run stays `running`; [`finish_run`] also
/// marks it as failed.
///
/// Non-finite values become `NULL` only in the statistics whose column accepts
/// it. In any other column, and in the final result, they are an error.
///
/// # Errors
///
/// Returns an error if:
/// - The run is not `running`, or the outcome is not valid ([`InvalidRun`]).
/// - Any database operation fails; the original [`sqlx::Error`] is kept.
pub async fn complete_run(
    pool: &PgPool,
    run_id: i64,
    result: &RunResult,
    recorder: &MemoryRecorder,
) -> Result<()> {
    // Dropping the transaction on any early return rolls it back.
    let mut tx = pool
        .begin()
        .await
        .context("failed to start the run transaction")?;

    // The lock keeps another connection from finishing the run meanwhile.
    let run: Option<(String, bool, i32)> = sqlx::query_as(
        "SELECT r.status, r.particles_recorded, cardinality(e.tickers)
         FROM runs r JOIN experiments e ON e.id = r.experiment_id
         WHERE r.id = $1
         FOR UPDATE OF r",
    )
    .bind(run_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to read the run")?;
    let (particles_recorded, assets) = match run {
        Some((status, particles, assets)) if status == "running" => (particles, assets as usize),
        other => {
            let status = other.map(|(status, ..)| status);
            return Err(InvalidRun::NotRunning { run_id, status }.into());
        }
    };
    validate(result, recorder, particles_recorded, assets)?;

    insert_iterations(&mut tx, run_id, &recorder.iterations).await?;
    insert_particles(&mut tx, run_id, &recorder.particles).await?;

    let duration_us = i64::try_from(result.duration.as_micros())
        .context("run duration is too long to be stored")?;
    let eval = &result.best.eval;
    sqlx::query(
        "UPDATE runs SET
            status = 'completed', finished_at = now(), iterations_completed = $2,
            total_evaluations = $3, duration_us = $4, stop_reason = $5,
            final_fitness = $6, final_expected_return = $7, final_risk = $8,
            final_penalty = $9, final_shortfall = $10, final_feasible = $11,
            final_weights = $12
         WHERE id = $1",
    )
    .bind(run_id)
    .bind(result.iterations_run as i64)
    .bind(result.total_evals as i64)
    .bind(duration_us)
    .bind(result.stop_reason.as_str())
    .bind(eval.fitness)
    .bind(eval.expected_return)
    .bind(eval.risk)
    .bind(eval.penalty)
    .bind(eval.shortfall)
    .bind(eval.feasible)
    .bind(result.best.weights.to_vec())
    .execute(&mut *tx)
    .await
    .context("failed to complete the run")?;

    tx.commit().await.context("failed to commit the run")
}

/// Marks a run as `failed`, storing the whole chain of `error`.
///
/// It is a single statement outside any other transaction, so rolling back the
/// records of a run never erases its failure.
///
/// # Errors
///
/// Returns an error if the run is not `running` ([`InvalidRun::NotRunning`]) or
/// the database operation fails.
pub async fn fail_run(pool: &PgPool, run_id: i64, error: &anyhow::Error) -> Result<()> {
    let updated = sqlx::query(
        "UPDATE runs SET status = 'failed', finished_at = now(), error_message = $2
         WHERE id = $1 AND status = 'running'",
    )
    .bind(run_id)
    .bind(format!("{error:#}"))
    .execute(pool)
    .await
    .context("failed to mark the run as failed")?;

    if updated.rows_affected() == 0 {
        let status = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
            .bind(run_id)
            .fetch_optional(pool)
            .await
            .context("failed to read the run status")?;
        return Err(InvalidRun::NotRunning { run_id, status }.into());
    }
    Ok(())
}

/// Checks that the result is storable and agrees with its records.
fn validate(
    result: &RunResult,
    recorder: &MemoryRecorder,
    particles_recorded: bool,
    assets: usize,
) -> Result<()> {
    let weights = &result.best.weights;
    ensure!(
        weights.len() == assets,
        InvalidRun::WeightCountMismatch {
            weights: weights.len(),
            assets,
        }
    );
    let eval = &result.best.eval;
    for (field, finite) in [
        ("fitness", eval.fitness.is_finite()),
        ("expected return", eval.expected_return.is_finite()),
        ("risk", eval.risk.is_finite()),
        ("penalty", eval.penalty.is_finite()),
        ("shortfall", eval.shortfall.is_finite()),
        ("weights", weights.iter().all(|weight| weight.is_finite())),
    ] {
        ensure!(finite, InvalidRun::NonFiniteResult { field });
    }

    ensure!(
        recorder.iterations.len() == result.iterations_run,
        InvalidRun::IterationCountMismatch {
            executed: result.iterations_run,
            recorded: recorder.iterations.len(),
        }
    );
    let expected = if particles_recorded {
        result.total_evals
    } else {
        0
    };
    ensure!(
        recorder.particles.len() == expected,
        InvalidRun::ParticleCountMismatch {
            expected,
            recorded: recorder.particles.len(),
        }
    );

    for record in &recorder.iterations {
        for (field, values) in [
            ("gbest_position", record.gbest_position.as_slice()),
            ("dist_to_centroid_mean", &[record.dist_to_centroid_mean]),
            ("pairwise_dist_mean", &[record.pairwise_dist_mean]),
            ("position_std_per_dim", &record.position_std_per_dim),
            ("velocity_norm_mean", &[record.velocity_norm_mean]),
            ("velocity_norm_max", &[record.velocity_norm_max]),
        ] {
            ensure_finite_record(record.iter, field, values)?;
        }
    }
    for record in &recorder.particles {
        ensure_finite_record(record.iter, "position", &record.position)?;
        ensure_finite_record(record.iter, "velocity", &record.velocity)?;
    }
    Ok(())
}

fn ensure_finite_record(iteration: usize, field: &'static str, values: &[f64]) -> Result<()> {
    ensure!(
        values.iter().all(|value| value.is_finite()),
        InvalidRun::NonFiniteRecord { iteration, field }
    );
    Ok(())
}

// Counts are sent as BIGINT: PostgreSQL converts them to the INTEGER columns
// and rejects any that does not fit, instead of truncating it.

async fn insert_iterations(
    connection: &mut PgConnection,
    run_id: i64,
    records: &[IterationRecord],
) -> Result<()> {
    for batch in records.chunks(ROWS_PER_INSERT) {
        let mut query = QueryBuilder::<Postgres>::new(
            "INSERT INTO run_iterations
                (run_id, iteration, gbest_fitness, gbest_return, gbest_risk, gbest_shortfall,
                 gbest_penalty, gbest_feasible, gbest_position, gbest_improved,
                 fitness_min, fitness_p25, fitness_median, fitness_mean, fitness_std,
                 fitness_p75, fitness_max, pbest_fitness_mean,
                 dist_to_centroid_mean, pairwise_dist_mean, position_std_per_dim,
                 velocity_norm_mean, velocity_norm_max,
                 feasible_count, pbest_improved, non_finite_count, elapsed_us) ",
        );
        query.push_values(batch, |mut row, record| {
            row.push_bind(run_id)
                .push_bind(record.iter as i64)
                .push_bind(finite_or_none(record.gbest_fitness))
                .push_bind(finite_or_none(record.gbest_return))
                .push_bind(finite_or_none(record.gbest_risk))
                .push_bind(finite_or_none(record.gbest_shortfall))
                .push_bind(finite_or_none(record.gbest_penalty))
                .push_bind(record.gbest_feasible)
                .push_bind(&record.gbest_position)
                .push_bind(record.gbest_improved)
                .push_bind(finite_or_none(record.fitness.min))
                .push_bind(finite_or_none(record.fitness.p25))
                .push_bind(finite_or_none(record.fitness.median))
                .push_bind(finite_or_none(record.fitness.mean))
                .push_bind(finite_or_none(record.fitness.std))
                .push_bind(finite_or_none(record.fitness.p75))
                .push_bind(finite_or_none(record.fitness.max))
                .push_bind(finite_or_none(record.pbest_fitness_mean))
                .push_bind(record.dist_to_centroid_mean)
                .push_bind(record.pairwise_dist_mean)
                .push_bind(&record.position_std_per_dim)
                .push_bind(record.velocity_norm_mean)
                .push_bind(record.velocity_norm_max)
                .push_bind(record.feasible_count as i64)
                .push_bind(record.pbest_improved as i64)
                .push_bind(record.non_finite_count as i64)
                .push_bind(record.elapsed_us as i64);
        });
        query
            .build()
            .execute(&mut *connection)
            .await
            .context("failed to insert the run iterations")?;
    }
    Ok(())
}

async fn insert_particles(
    connection: &mut PgConnection,
    run_id: i64,
    records: &[ParticleRecord],
) -> Result<()> {
    for batch in records.chunks(ROWS_PER_INSERT) {
        let mut query = QueryBuilder::<Postgres>::new(
            "INSERT INTO run_particle_iterations
                (run_id, iteration, particle_id, position, velocity, fitness, expected_return,
                 risk, penalty, shortfall, feasible, pbest_fitness) ",
        );
        query.push_values(batch, |mut row, record| {
            row.push_bind(run_id)
                .push_bind(record.iter as i64)
                .push_bind(record.particle_id as i64)
                .push_bind(&record.position)
                .push_bind(&record.velocity)
                .push_bind(finite_or_none(record.fitness))
                .push_bind(finite_or_none(record.expected_return))
                .push_bind(finite_or_none(record.risk))
                .push_bind(finite_or_none(record.penalty))
                .push_bind(finite_or_none(record.shortfall))
                .push_bind(record.feasible)
                .push_bind(finite_or_none(record.pbest_fitness));
        });
        query
            .build()
            .execute(&mut *connection)
            .await
            .context("failed to insert the run particles")?;
    }
    Ok(())
}
