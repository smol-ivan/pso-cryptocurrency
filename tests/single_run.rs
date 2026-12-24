//! `run_single`: what `optimize-single-test` stores for one optimization.
//!
//! These tests use PostgreSQL and are `#[ignore]`; run them with `just test-db`.

mod support;

use config::Environment;
use ndarray::Array2;
use ndarray_rand::rand::SeedableRng;
use ndarray_rand::rand::rngs::StdRng;
use pso_cryptocurrency::config::Settings;
use pso_cryptocurrency::domain::Dataset;
use pso_cryptocurrency::experiments::run_single;
use pso_cryptocurrency::optimizer::pso::{InertiaParams, NoopRecorder, Pso, VelocityConfig};
use sqlx::PgPool;

use support::{FULL_TOML, load_toml, sample_returns};

const TICKERS: [&str; 3] = ["BTC", "ETH", "SOL"];
/// Values given by the CLI, all different from those in [`FULL_TOML`].
const CLI_TARGET: f64 = 0.012_345_678_901_234_567;
const CLI_SEED: u64 = 977;

/// Settings as `main` leaves them: the file, then the CLI overrides.
fn settings(target_return: f64) -> Settings {
    let environment = Environment::with_prefix("PSO_SINGLE_TEST_UNUSED");
    let mut settings = load_toml(FULL_TOML, environment, Some("postgres://db")).unwrap();
    settings.dataset.tickers = TICKERS.map(str::to_owned).to_vec();
    settings.pso.swarm_size = 6;
    settings.pso.iterations = 15;
    settings.recording.particles = true;
    // Parameters that need all 17 digits: storing them must not round them.
    settings.pso.velocity = VelocityConfig::Inertia(InertiaParams {
        c1: 1.496_179_765_663_188_4,
        c2: 1.496_179_765_663_188_4,
        inertia: 0.729_843_788_128_357_9,
    });
    settings
        .apply_cli_overrides(Some(target_return), Some(CLI_SEED))
        .unwrap();
    settings
}

fn dataset() -> Dataset {
    Dataset::new(
        TICKERS.map(str::to_owned).to_vec(),
        (0..4).map(|day| 1_704_067_200 + day * 86_400).collect(),
        sample_returns(),
    )
    .unwrap()
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// `--target-return` and `--seed` reach both the configuration and the run.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn stores_the_values_given_by_the_cli(pool: PgPool) {
    let run = run_single(&pool, &settings(CLI_TARGET), &dataset())
        .await
        .unwrap();

    let (name, seed, target, config_seed, config_target): (String, i64, f64, i64, f64) =
        sqlx::query_as(
            "SELECT e.name, r.seed, r.target_return,
                    (e.config #>> '{pso,seed}')::bigint,
                    (e.config #>> '{single_test,target_return}')::double precision
             FROM runs r JOIN experiments e ON e.id = r.experiment_id
             WHERE r.id = $1 AND e.id = $2",
        )
        .bind(run.run_id)
        .bind(run.experiment_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(name, "single-test");
    assert_eq!((seed, config_seed), (CLI_SEED as i64, CLI_SEED as i64));
    assert_eq!((target, config_target), (CLI_TARGET, CLI_TARGET));
}

/// The database alone is enough to repeat a run and get the same bits.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn stored_data_reproduces_the_run_bit_by_bit(pool: PgPool) {
    // Only the id leaves this block: everything below comes from the database.
    let run_id = {
        let (settings, dataset) = (settings(CLI_TARGET), dataset());
        run_single(&pool, &settings, &dataset).await.unwrap().run_id
    };

    let (experiment_id, seed, target_return, fitness, weights): (i64, i64, f64, f64, Vec<f64>) =
        sqlx::query_as(
            "SELECT experiment_id, seed, target_return, final_fitness, final_weights
             FROM runs WHERE id = $1",
        )
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let config: serde_json::Value =
        sqlx::query_scalar("SELECT config FROM experiments WHERE id = $1")
            .bind(experiment_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let config: Settings = serde_json::from_value(config).unwrap();
    let rows: Vec<Vec<f64>> = sqlx::query_scalar(
        "SELECT returns FROM experiment_returns WHERE experiment_id = $1 ORDER BY timestamp",
    )
    .bind(experiment_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let returns = Array2::from_shape_vec((rows.len(), rows[0].len()), rows.concat()).unwrap();

    let repeated = Pso::new(
        config.pso.fitness.build(),
        config.pso.velocity.build(),
        returns.ncols(),
        config.pso.swarm_size,
        returns,
        target_return,
        config.pso.iterations,
        StdRng::seed_from_u64(seed as u64),
    )
    .optimization(&mut NoopRecorder)
    .unwrap();

    let bits = |values: &[f64]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&repeated.best.weights.to_vec()), bits(&weights));
    assert_eq!(repeated.best.eval.fitness.to_bits(), fitness.to_bits());
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn stores_particles_only_when_configured(pool: PgPool) {
    for (particles, expected) in [(false, 0), (true, 6 * 15)] {
        let mut settings = settings(CLI_TARGET);
        settings.recording.particles = particles;
        let before = count(&pool, "run_particle_iterations").await;

        let run = run_single(&pool, &settings, &dataset()).await.unwrap();

        let recorded: bool =
            sqlx::query_scalar("SELECT particles_recorded FROM runs WHERE id = $1")
                .bind(run.run_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(recorded, particles);
        let after = count(&pool, "run_particle_iterations").await;
        assert_eq!(after - before, expected);
    }
    assert_eq!(count(&pool, "run_iterations").await, 2 * 15);
}

/// No portfolio reaches the target: a valid, infeasible result.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn unreachable_target_is_completed_and_infeasible(pool: PgPool) {
    let run = run_single(&pool, &settings(0.5), &dataset()).await.unwrap();

    assert!(!run.result.best.eval.feasible);
    let stored: (String, bool) =
        sqlx::query_as("SELECT status, final_feasible FROM runs WHERE id = $1")
            .bind(run.run_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, ("completed".to_owned(), false));
}

/// Without the id, the user could not find the failed run.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn error_after_creating_the_run_names_it(pool: PgPool) {
    sqlx::raw_sql("ALTER TABLE run_iterations ADD CONSTRAINT forced_failure CHECK (iteration < 3)")
        .execute(&pool)
        .await
        .unwrap();

    let error = run_single(&pool, &settings(CLI_TARGET), &dataset())
        .await
        .unwrap_err();

    let (run_id, experiment_id, status): (i64, i64, String) =
        sqlx::query_as("SELECT id, experiment_id, status FROM runs")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "failed");
    let message = format!("{error:#}");
    assert!(
        message.contains(&format!("run {run_id} of experiment {experiment_id}"))
            && message.contains("forced_failure"),
        "{message}"
    );
}
