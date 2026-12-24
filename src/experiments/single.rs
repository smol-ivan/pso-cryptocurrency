//! One stored optimization: an experiment with a single run.

use anyhow::{Context, Result};
use ndarray_rand::rand::SeedableRng;
use ndarray_rand::rand::rngs::StdRng;
use sqlx::PgPool;

use super::{NewRun, create_experiment, create_run, finish_run};
use crate::config::Settings;
use crate::domain::Dataset;
use crate::optimizer::pso::{MemoryRecorder, Pso, RunResult};

/// Name of the experiments created by [`run_single`].
const EXPERIMENT_NAME: &str = "single-test";

/// A stored run and its result.
#[derive(Debug)]
pub struct SingleRun {
    pub experiment_id: i64,
    pub run_id: i64,
    pub result: RunResult,
}

/// Creates an experiment with one run, executes it, and stores its outcome.
///
/// The target return, the seed, and every other parameter come from
/// `settings`, which is also the configuration stored in the experiment. The
/// stored configuration is therefore the one that was used, as long as any CLI
/// override is applied to `settings` before calling this function.
///
/// The experiment and the run are committed before the optimization starts,
/// and no transaction is open while it runs.
///
/// # Errors
///
/// Returns an error if the experiment or the run cannot be created, the
/// optimization fails, or its outcome cannot be stored. Once they exist, the
/// error names the experiment and the run; the run is left as `failed` (see
/// [`finish_run`]).
pub async fn run_single(
    pool: &PgPool,
    settings: &Settings,
    dataset: &Dataset,
) -> Result<SingleRun> {
    let new_run = NewRun {
        target_return: settings.single_test.target_return,
        seed: settings.pso.seed,
        iterations: settings.pso.iterations,
        particles_recorded: settings.recording.particles,
    };

    let experiment_id = create_experiment(pool, EXPERIMENT_NAME, None, dataset, settings).await?;
    let run_id = create_run(pool, experiment_id, &new_run)
        .await
        .with_context(|| format!("experiment {experiment_id} was left without a run"))?;

    let mut recorder = MemoryRecorder::new(new_run.particles_recorded);
    let outcome = Pso::new(
        settings.pso.fitness.build(),
        settings.pso.velocity.build(),
        dataset.assets.len(),
        settings.pso.swarm_size,
        dataset.returns.clone(),
        new_run.target_return,
        new_run.iterations,
        StdRng::seed_from_u64(new_run.seed),
    )
    .optimization(&mut recorder);

    let result = finish_run(pool, run_id, outcome, &recorder)
        .await
        .with_context(|| format!("run {run_id} of experiment {experiment_id} did not complete"))?;

    Ok(SingleRun {
        experiment_id,
        run_id,
        result,
    })
}
