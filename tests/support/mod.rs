//! Shared fixtures for the integration tests.
//!
//! Each file in `tests/` is compiled as its own crate and uses only part of
//! this module, so unused-item warnings are silenced here.
#![allow(dead_code)]

use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use config::Environment;
use ndarray::{Array2, array};
use pso_cryptocurrency::config::Settings;
use sqlx::PgPool;

/// Target return used with [`sample_returns`].
pub const TARGET: f64 = 0.02;

/// Small 4 × 3 return matrix (rows = observations, columns = assets).
pub fn sample_returns() -> Array2<f64> {
    array![
        [0.01, 0.02, -0.01],
        [0.03, -0.02, 0.04],
        [-0.01, 0.01, 0.02],
        [0.02, 0.03, -0.03],
    ]
}

pub const MINIMAL_TOML: &str = r#"
[dataset]
tickers = ["BTC"]
start = 2024-01-01T00:00:00Z
end = 2024-01-02T00:00:00Z

[pso]
swarm_size = 2
iterations = 1
seed = 42

[single_test]
target_return = 0.01
"#;

pub const FULL_TOML: &str = r#"
[database]
max_connections = 5

[dataset]
tickers = ["AAPL", "NVDA"]
start = 2024-01-01T00:00:00Z
end = 2024-01-10T23:59:59Z
periods_per_year = 365.0

[pso]
swarm_size = 45
iterations = 125
seed = 42

[pso.fitness]
penalty = 75.0
eps = 0.00001

[pso.fitness.risk]
kind = "variance"

[pso.velocity]
kind = "inertia"
c1 = 0.6
c2 = 1.1
inertia = 0.7

[recording]
particles = false

[single_test]
target_return = 0.01
"#;

/// Writes a temporary TOML file so tests exercise the same file loader as the CLI.
pub fn load_toml(
    contents: &str,
    environment: Environment,
    database_url: Option<&str>,
) -> Result<Settings> {
    let path = std::env::temp_dir().join(format!(
        "pso-config-{}-{}.toml",
        std::process::id(),
        unique_suffix()
    ));
    fs::write(&path, contents)?;
    let result = Settings::from_sources(
        path.to_str().expect("temporary path must be valid UTF-8"),
        environment,
        database_url.map(str::to_owned),
    );
    fs::remove_file(path)?;
    result
}

/// Starts counting the `INSERT` statements that finish on `table`.
/// Sequences ignore rollbacks, so the count survives a failed transaction.
pub async fn count_batches(pool: &PgPool, table: &str) {
    sqlx::raw_sql(&format!(
        "CREATE SEQUENCE batches;
         CREATE FUNCTION count_batch() RETURNS trigger LANGUAGE plpgsql AS
             $$ BEGIN PERFORM nextval('batches'); RETURN NULL; END $$;
         CREATE TRIGGER count_batch AFTER INSERT ON {table}
             FOR EACH STATEMENT EXECUTE FUNCTION count_batch();"
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// Statements counted since [`count_batches`].
pub async fn batches_inserted(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM batches")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Different for every call in this process. The clock is not enough: tests
/// running in parallel can read the same time and share a file.
fn unique_suffix() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
