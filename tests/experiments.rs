//! Creating an experiment together with its return matrix.
//!
//! Tests that use PostgreSQL are `#[ignore]`; run them with `just test-db`.

mod support;

use config::Environment;
use ndarray::{Array2, array};
use pso_cryptocurrency::build_info::algorithm_version;
use pso_cryptocurrency::config::Settings;
use pso_cryptocurrency::domain::{Dataset, DatasetStats};
use pso_cryptocurrency::experiments::{
    InvalidExperiment, RETURN_ROWS_PER_INSERT, create_experiment,
};
use pso_cryptocurrency::market_data::dataset::build;
use sqlx::PgPool;
use time::OffsetDateTime;

use support::{FULL_TOML, load_toml};

const DAY0: i64 = 1_704_067_200; // 2024-01-01 00:00 UTC
const DAY: i64 = 86_400;

fn at(unix: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(unix).unwrap()
}

fn tickers(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Valid settings whose configured tickers are `names`, in that order.
fn settings_for(names: &[&str]) -> Settings {
    let environment = Environment::with_prefix("PSO_EXPERIMENTS_TEST_UNUSED");
    let mut settings = load_toml(FULL_TOML, environment, Some("postgres://db")).unwrap();
    settings.dataset.tickers = tickers(names);
    settings
}

/// Two assets, three days.
fn small_dataset() -> Dataset {
    Dataset::new(
        tickers(&["BTC", "ETH"]),
        vec![DAY0, DAY0 + DAY, DAY0 + 2 * DAY],
        array![[0.01, 0.02], [-0.01, 0.03], [0.02, -0.04]],
    )
    .unwrap()
}

/// Two full batches plus one row, with values that need all their bits.
fn three_batch_dataset() -> Dataset {
    let rows = 2 * RETURN_ROWS_PER_INSERT + 1;
    Dataset::new(
        tickers(&["BTC", "ETH"]),
        (0..rows as i64).map(|day| DAY0 + day * DAY).collect(),
        Array2::from_shape_fn((rows, 2), |(row, column)| {
            ((row * 2 + column) as f64).sin() / 30.0
        }),
    )
    .unwrap()
}

/// Counts the `INSERT` statements that finish on `experiment_returns`.
/// Sequences ignore rollbacks, so the count survives a failed transaction.
async fn count_batches(pool: &PgPool) {
    sqlx::raw_sql(
        "CREATE SEQUENCE batches;
         CREATE FUNCTION count_batch() RETURNS trigger LANGUAGE plpgsql AS
             $$ BEGIN PERFORM nextval('batches'); RETURN NULL; END $$;
         CREATE TRIGGER count_batch AFTER INSERT ON experiment_returns
             FOR EACH STATEMENT EXECUTE FUNCTION count_batch();",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn batches_inserted(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM batches")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn stored_returns(pool: &PgPool, experiment_id: i64) -> Vec<(i64, Vec<f64>)> {
    sqlx::query_as(
        "SELECT timestamp, returns FROM experiment_returns
         WHERE experiment_id = $1 ORDER BY timestamp",
    )
    .bind(experiment_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// From known prices to the stored matrix: each row carries the timestamp of
/// the **final** price of its returns.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn stored_rows_carry_the_timestamp_of_the_final_price(pool: PgPool) {
    // BBB has no price on day 2, so that day is dropped for both assets and
    // the last return goes from day 1 to day 3.
    let prices = [
        ("AAA", 0, 100.0),
        ("AAA", 1, 110.0),
        ("AAA", 2, 500.0),
        ("AAA", 3, 99.0),
        ("BBB", 0, 50.0),
        ("BBB", 1, 40.0),
        ("BBB", 3, 60.0),
    ];
    for (symbol, day, close) in prices {
        sqlx::query(
            "INSERT INTO market_prices (symbol, timestamp, open, high, low, close, adjclose, volume)
             VALUES ($1, $2, $3, $3, $3, $3, $3, 0)",
        )
        .bind(symbol)
        .bind(DAY0 + day * DAY)
        .bind(close)
        .execute(&pool)
        .await
        .unwrap();
    }
    // Not alphabetical, to check that columns follow the requested order.
    let names = ["BBB", "AAA"];
    let dataset = build(&pool, &tickers(&names), at(DAY0), at(DAY0 + 10 * DAY))
        .await
        .unwrap();

    let id = create_experiment(&pool, "known prices", None, &dataset, &settings_for(&names))
        .await
        .unwrap();

    assert_eq!(
        stored_returns(&pool, id).await,
        [
            (DAY0 + DAY, vec![40.0 / 50.0 - 1.0, 110.0 / 100.0 - 1.0]),
            (DAY0 + 3 * DAY, vec![60.0 / 40.0 - 1.0, 99.0 / 110.0 - 1.0]),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn matrix_larger_than_one_batch_is_stored_identical(pool: PgPool) {
    count_batches(&pool).await;
    let dataset = three_batch_dataset();

    let id = create_experiment(
        &pool,
        "large",
        None,
        &dataset,
        &settings_for(&["BTC", "ETH"]),
    )
    .await
    .unwrap();

    assert_eq!(batches_inserted(&pool).await, 3);
    // Compare bits: `==` would accept 0.0 in place of -0.0.
    let bits = |row: &[f64]| row.iter().map(|value| value.to_bits()).collect::<Vec<_>>();
    let stored: Vec<_> = stored_returns(&pool, id)
        .await
        .iter()
        .map(|(timestamp, row)| (*timestamp, bits(row)))
        .collect();
    let expected: Vec<_> = dataset
        .timestamps
        .iter()
        .zip(dataset.returns.rows())
        .map(|(timestamp, row)| (*timestamp, bits(&row.to_vec())))
        .collect();
    assert_eq!(stored, expected);
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn experiment_row_describes_the_dataset_and_configuration(pool: PgPool) {
    let dataset = small_dataset();
    let settings = settings_for(&["BTC", "ETH"]);

    let id = create_experiment(&pool, "baseline", Some("first try"), &dataset, &settings)
        .await
        .unwrap();

    type Row = (
        String,
        Option<String>,
        Vec<String>,
        OffsetDateTime,
        OffsetDateTime,
        i32,
        String,
    );
    let row: Row = sqlx::query_as(
        "SELECT name, description, tickers, dataset_start, dataset_end, n_observations,
                algorithm_version
         FROM experiments WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "baseline".to_owned(),
            Some("first try".to_owned()),
            tickers(&["BTC", "ETH"]),
            at(DAY0),
            at(DAY0 + 2 * DAY),
            3,
            algorithm_version(),
        )
    );

    // PostgreSQL compares the JSON, so decoding cannot round any number.
    let stats = DatasetStats::from_dataset(&dataset, settings.dataset.periods_per_year).unwrap();
    let (same_stats, same_config): (bool, bool) =
        sqlx::query_as("SELECT dataset_stats = $2, config = $3 FROM experiments WHERE id = $1")
            .bind(id)
            .bind(serde_json::to_value(stats).unwrap())
            .bind(settings.effective_config_json())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(same_stats, "dataset_stats differ");
    assert!(same_config, "config differs");
}

/// PostgreSQL rejects a row of the second batch, once the first one is in.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn failure_after_the_first_batch_leaves_nothing_behind(pool: PgPool) {
    count_batches(&pool).await;
    let dataset = three_batch_dataset();
    let rejected = dataset.timestamps[RETURN_ROWS_PER_INSERT + 10];
    sqlx::raw_sql(&format!(
        "ALTER TABLE experiment_returns
         ADD CONSTRAINT forced_failure CHECK (timestamp <> {rejected})"
    ))
    .execute(&pool)
    .await
    .unwrap();

    let error = create_experiment(
        &pool,
        "fails",
        None,
        &dataset,
        &settings_for(&["BTC", "ETH"]),
    )
    .await
    .unwrap_err();

    let constraint = error
        .downcast_ref::<sqlx::Error>()
        .and_then(|error| error.as_database_error())
        .and_then(|error| error.constraint());
    assert_eq!(constraint, Some("forced_failure"), "{error:?}");
    assert_eq!(batches_inserted(&pool).await, 1);

    let left: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM experiments), (SELECT count(*) FROM experiment_returns)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (0, 0), "(experiments, experiment_returns)");
}

/// Expects `create_experiment` to reject the dataset without using the
/// database: nothing listens at the pool's address.
async fn assert_rejected(dataset: Dataset, config: &[&str], expected: InvalidExperiment) {
    let pool = PgPool::connect_lazy("postgres://unused").unwrap();
    let error = create_experiment(&pool, "invalid", None, &dataset, &settings_for(config))
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<InvalidExperiment>(),
        Some(&expected),
        "{error:?}"
    );
}

// `Dataset::new` already rejects most of these cases, but its fields are
// public, so the tests below break a valid dataset afterwards.

#[tokio::test]
async fn rejects_a_matrix_without_one_column_per_asset() {
    let mut dataset = small_dataset();
    dataset.assets.push("SOL".to_owned());
    assert_rejected(
        dataset,
        &["BTC", "ETH", "SOL"],
        InvalidExperiment::AssetCountMismatch {
            assets: 3,
            columns: 2,
        },
    )
    .await;
}

#[tokio::test]
async fn rejects_a_matrix_without_one_row_per_timestamp() {
    let mut dataset = small_dataset();
    dataset.timestamps.pop();
    assert_rejected(
        dataset,
        &["BTC", "ETH"],
        InvalidExperiment::ObservationCountMismatch {
            timestamps: 2,
            rows: 3,
        },
    )
    .await;
}

/// With one observation the variance is always 0; with none it is undefined.
#[tokio::test]
async fn rejects_fewer_than_two_observations() {
    for found in [0, 1] {
        let mut dataset = small_dataset();
        dataset.timestamps.truncate(found);
        dataset.returns = Array2::zeros((found, 2));
        assert_rejected(
            dataset,
            &["BTC", "ETH"],
            InvalidExperiment::TooFewObservations { found },
        )
        .await;
    }
}

/// The last case has the same tickers in another order.
#[tokio::test]
async fn rejects_tickers_that_differ_from_the_configuration() {
    for config in [["BTC", "SOL"], ["ETH", "BTC"]] {
        assert_rejected(
            small_dataset(),
            &config,
            InvalidExperiment::TickersDifferFromConfig {
                dataset: tickers(&["BTC", "ETH"]),
                config: tickers(&config),
            },
        )
        .await;
    }
}

#[tokio::test]
async fn rejects_repeated_or_unordered_timestamps() {
    for current in [DAY0 + DAY, DAY0] {
        let mut dataset = small_dataset();
        dataset.timestamps[2] = current;
        assert_rejected(
            dataset,
            &["BTC", "ETH"],
            InvalidExperiment::TimestampsNotIncreasing {
                previous: DAY0 + DAY,
                current,
            },
        )
        .await;
    }
}

#[tokio::test]
async fn rejects_non_finite_returns() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut dataset = small_dataset();
        dataset.returns[[1, 1]] = value;
        assert_rejected(
            dataset,
            &["BTC", "ETH"],
            InvalidExperiment::NonFiniteReturn {
                asset: "ETH".to_owned(),
                timestamp: DAY0 + DAY,
            },
        )
        .await;
    }
}
