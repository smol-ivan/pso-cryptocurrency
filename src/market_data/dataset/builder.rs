//! Historical market data retrieval and dataset construction.
//!
//! This module retrieves historical asset prices from PostgreSQL,
//! validates and aligns observations across the requested assets,
//! and transforms prices into simple returns.
//!
//! The resulting dataset contains a two-dimensional return matrix,
//! where rows represent observation periods and columns represent
//! assets in the same order as the input asset list.
use sqlx::Row;
use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::{Context, Result, ensure};
use ndarray::Array2;
use sqlx::PgPool;
use time::OffsetDateTime;

use crate::domain::Dataset;

/// Minimum number of shared price timestamps: one more than
/// [`Dataset::MIN_OBSERVATIONS`], because each return needs two prices.
pub const MIN_PRICE_OBSERVATIONS: usize = Dataset::MIN_OBSERVATIONS + 1;

/// Builds a dataset of historical asset returns from stored market prices.
///
/// This function retrieves closing prices for the requested assets within
/// the specified date range. Only timestamps shared by all requested
/// assets are retained, ensuring temporal alignment across price series.
///
/// Prices are organized into a matrix and transformed into simple
/// period returns using:
///
/// $$R_{i,t} = \frac{P_{i,t}}{P_{i,t-1}} - 1$$
///
/// Where:
/// - $R_{i,t}$ represents the return of asset $i$ at period $t$.
/// - $P_{i,t}$ represents the closing price of asset $i$ at period $t$.
/// - $P_{i,t-1}$ represents the previous closing price of asset $i$.
///
/// # Arguments
///
/// * `pool` - PostgreSQL connection pool.
/// * `assets` - Ordered list of asset ticker symbols to include.
/// * `start` - Beginning of the historical data range.
/// * `end` - End of the historical data range.
///
/// # Returns
///
/// A [`Dataset`] containing:
/// - The requested asset symbols in their original order.
/// - The timestamp of each return observation: that of its final price
///   ($P_{i,t}$), so the first shared timestamp has no observation.
/// - A two-dimensional matrix of simple returns, with observations
///   as rows and assets as columns.
///
/// # Errors
///
/// Returns an error if:
/// - No assets are provided, or a ticker is empty or repeated.
/// - The start date is not earlier than the end date.
/// - The database query fails or retrieved rows cannot be decoded.
/// - Fewer than [`MIN_PRICE_OBSERVATIONS`] timestamps are shared by all
///   assets (for example, because `update-db` was not run for a ticker).
/// - A closing price is not finite or not strictly positive.
/// - The resulting [`Dataset`] fails its own validation.
pub async fn build(
    pool: &PgPool,
    assets: &[String],
    start: OffsetDateTime,
    end: OffsetDateTime,
) -> Result<Dataset> {
    ensure!(!assets.is_empty(), "at least one asset must be specified");
    ensure!(
        assets.iter().all(|asset| !asset.is_empty()),
        "asset tickers must not be empty"
    );
    let unique: HashSet<&String> = assets.iter().collect();
    ensure!(
        unique.len() == assets.len(),
        "asset tickers must not contain duplicates"
    );
    ensure!(start < end, "start date must be earlier than end date");

    let symbols = assets.to_vec();

    // Retrieve closing prices for the requested assets within the specified
    // date range.
    //
    // The `common_dates` CTE identifies timestamps where all requested assets
    // have available price records. This ensures that every observation
    // contains data for the complete asset set.
    //
    // The main query retrieves the corresponding closing prices and orders
    // them chronologically, grouping assets by timestamp.
    let rows = sqlx::query(
        r#"
        WITH common_dates AS (
            SELECT timestamp
            FROM market_prices
            WHERE symbol = ANY($1::text[])
              AND timestamp >= $2
              AND timestamp <= $3
            GROUP BY timestamp
            HAVING COUNT(DISTINCT symbol) = cardinality($1::text[])
        )

        SELECT
            mp.timestamp,
            mp.symbol,
            mp.close::DOUBLE PRECISION AS close
        FROM market_prices mp
        INNER JOIN common_dates cd
            ON mp.timestamp = cd.timestamp
        WHERE mp.symbol = ANY($1::text[])
        ORDER BY mp.timestamp, mp.symbol
        "#,
    )
    .bind(&symbols)
    .bind(start.unix_timestamp())
    .bind(end.unix_timestamp())
    .fetch_all(pool)
    .await
    .context("Error trying to fetch data")?;

    // Group prices by timestamp (BTreeMap keeps them in chronological order).
    let mut prices_by_timestamp: BTreeMap<i64, HashMap<String, f64>> = BTreeMap::new();

    for row in rows {
        let timestamp: i64 = row.try_get("timestamp")?;
        let symbol: String = row.try_get("symbol")?;
        let close: f64 = row.try_get("close")?;

        // A zero price would make the next return infinite; NaN would spread
        // through every calculation.
        ensure!(
            close.is_finite() && close > 0.0,
            "invalid close price {close} for {symbol} at timestamp {timestamp}"
        );

        prices_by_timestamp
            .entry(timestamp)
            .or_default()
            .insert(symbol, close);
    }

    let n_timestamps = prices_by_timestamp.len();
    ensure!(
        n_timestamps >= MIN_PRICE_OBSERVATIONS,
        "only {n_timestamps} timestamp(s) shared by all of {assets:?} between {start} and {end}; \
         at least {MIN_PRICE_OBSERVATIONS} are needed. Did you run `update-db` for these tickers and dates?"
    );

    // Build the price matrix while preserving the original asset order.
    let mut timestamps = Vec::with_capacity(n_timestamps);
    let mut prices = Vec::with_capacity(n_timestamps * assets.len());

    for (timestamp, asset_prices) in &prices_by_timestamp {
        timestamps.push(*timestamp);

        for asset in assets {
            let price = asset_prices.get(asset).with_context(|| {
                format!("asset {asset} price not found for timestamp {timestamp}")
            })?;
            prices.push(*price);
        }
    }

    // TODO: Validate continuity between consecutive observations
    // if daily returns are required.

    // Simple returns between consecutive timestamps.
    let n_assets = assets.len();
    let mut returns = Vec::with_capacity((n_timestamps - 1) * n_assets);

    for t in 1..n_timestamps {
        for asset_idx in 0..n_assets {
            let previous_price = prices[(t - 1) * n_assets + asset_idx];
            let current_price = prices[t * n_assets + asset_idx];
            returns.push(current_price / previous_price - 1.0);
        }
    }

    let returns = Array2::from_shape_vec((n_timestamps - 1, n_assets), returns)?;
    // Each return is labeled with its final price, so the first timestamp is dropped.
    let return_timestamps = timestamps.into_iter().skip(1).collect();

    Dataset::new(assets.to_vec(), return_timestamps, returns)
}
