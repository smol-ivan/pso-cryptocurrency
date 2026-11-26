//! `Dataset` invariants and `dataset::build` validation.
//!
//! Tests that read from PostgreSQL are `#[ignore]`; run them with `just test-db`.

use ndarray::{Array2, array};
use pso_cryptocurrency::domain::{Dataset, TargetReturnBounds};
use pso_cryptocurrency::market_data::dataset::build;
use sqlx::PgPool;
use time::OffsetDateTime;

fn tickers(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn accepts_a_valid_dataset() {
    let dataset = Dataset::new(
        tickers(&["BTC", "ETH"]),
        vec![1, 2],
        array![[0.01, 0.02], [-0.01, 0.03]],
    );
    assert!(dataset.is_ok());
}

#[test]
fn rejects_fewer_than_two_observations() {
    let one_row = Dataset::new(tickers(&["BTC"]), vec![1], array![[0.01]]);
    let no_rows = Dataset::new(tickers(&["BTC"]), vec![], Array2::zeros((0, 1)));

    assert!(one_row.unwrap_err().to_string().contains("at least 2"));
    assert!(no_rows.is_err());
}

#[test]
fn rejects_mismatched_shapes() {
    let returns = array![[0.01, 0.02], [-0.01, 0.03]];
    assert!(Dataset::new(tickers(&["BTC"]), vec![1, 2], returns.clone()).is_err());
    assert!(Dataset::new(tickers(&["BTC", "ETH"]), vec![1], returns).is_err());
    assert!(Dataset::new(vec![], vec![1, 2], Array2::zeros((2, 0))).is_err());
}

#[test]
fn rejects_non_finite_returns_and_names_the_asset() {
    for bad in [f64::NAN, f64::INFINITY] {
        let error = Dataset::new(
            tickers(&["BTC", "ETH"]),
            vec![10, 20],
            array![[0.01, 0.02], [-0.01, bad]],
        )
        .unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("ETH") && message.contains("20"),
            "{message}"
        );
    }
}

#[test]
fn bounds_are_min_and_max_asset_means() {
    let dataset = Dataset::new(
        tickers(&["BTC", "ETH"]),
        vec![1, 2],
        array![[0.01, 0.04], [0.03, 0.00]],
    )
    .unwrap();
    assert_eq!(
        dataset.target_return_bounds().unwrap(),
        TargetReturnBounds {
            min: 0.02,
            max: 0.02
        }
    );
}

async fn insert_prices(pool: &PgPool, symbol: &str, closes: &[(i64, f64)]) {
    for &(timestamp, close) in closes {
        sqlx::query(
            "INSERT INTO market_prices (symbol, timestamp, open, high, low, close, adjclose, volume)
             VALUES ($1, $2, $3, $3, $3, $3, $3, 0)",
        )
        .bind(symbol)
        .bind(timestamp)
        .bind(close)
        .execute(pool)
        .await
        .unwrap();
    }
}

const DAY0: i64 = 1_704_067_200; // 2024-01-01 00:00 UTC
const DAY: i64 = 86_400;
const START: i64 = DAY0;
const END: i64 = DAY0 + 365 * DAY;

fn at(unix: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(unix).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn build_computes_simple_returns_in_ticker_order(pool: PgPool) {
    insert_prices(
        &pool,
        "AAA",
        &[(DAY0, 100.0), (DAY0 + DAY, 110.0), (DAY0 + 2 * DAY, 99.0)],
    )
    .await;
    insert_prices(
        &pool,
        "BBB",
        &[(DAY0, 50.0), (DAY0 + DAY, 50.0), (DAY0 + 2 * DAY, 60.0)],
    )
    .await;

    // Requested order differs from alphabetical order on purpose.
    let dataset = build(&pool, &tickers(&["BBB", "AAA"]), at(START), at(END))
        .await
        .unwrap();

    assert_eq!(dataset.assets, ["BBB", "AAA"]);
    assert_eq!(dataset.timestamps, [DAY0 + DAY, DAY0 + 2 * DAY]);
    let expected = array![[0.0, 0.1], [0.2, -0.1]];
    let max_error = (&dataset.returns - &expected)
        .iter()
        .fold(0.0_f64, |acc, value| acc.max(value.abs()));
    assert!(max_error < 1e-12, "{}", dataset.returns);
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn build_fails_clearly_when_tickers_have_no_data(pool: PgPool) {
    let error = build(&pool, &tickers(&["MISSING"]), at(START), at(END))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("update-db"), "{error}");
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn build_fails_when_too_few_common_timestamps(pool: PgPool) {
    // Two prices each, but only one shared timestamp.
    insert_prices(&pool, "AAA", &[(DAY0, 100.0), (DAY0 + DAY, 110.0)]).await;
    insert_prices(&pool, "BBB", &[(DAY0 + DAY, 50.0), (DAY0 + 2 * DAY, 55.0)]).await;

    let error = build(&pool, &tickers(&["AAA", "BBB"]), at(START), at(END))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("only 1 timestamp"), "{error}");
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn build_rejects_non_positive_prices(pool: PgPool) {
    insert_prices(
        &pool,
        "AAA",
        &[(DAY0, 100.0), (DAY0 + DAY, 0.0), (DAY0 + 2 * DAY, 90.0)],
    )
    .await;

    let error = build(&pool, &tickers(&["AAA"]), at(START), at(END))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("invalid close price"), "{error}");
}

#[tokio::test]
async fn build_rejects_duplicate_tickers_before_querying() {
    // The pool is never used: validation fails first.
    let pool = PgPool::connect_lazy("postgres://unused").unwrap();
    let error = build(&pool, &tickers(&["AAA", "AAA"]), at(START), at(END))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("duplicates"));
}
