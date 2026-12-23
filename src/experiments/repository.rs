//! PostgreSQL repository for experiments.

use std::fmt;

use anyhow::{Context, Result, ensure};
use ndarray::Axis;
use sqlx::{PgPool, Postgres, QueryBuilder};
use time::OffsetDateTime;

use crate::build_info::algorithm_version;
use crate::config::Settings;
use crate::domain::{Dataset, DatasetStats};

/// Rows of the return matrix sent in each `INSERT` statement.
///
/// PostgreSQL accepts at most 65 535 parameters per statement and each row
/// uses three, so this stays far below the limit.
pub const RETURN_ROWS_PER_INSERT: usize = 1_000;

/// Why [`create_experiment`] rejected its input before touching the database.
///
/// It is returned inside an [`anyhow::Error`]; recover it with
/// `error.downcast_ref::<InvalidExperiment>()`.
#[derive(Debug, Clone, PartialEq)]
pub enum InvalidExperiment {
    /// The return matrix does not have one column per asset.
    AssetCountMismatch { assets: usize, columns: usize },

    /// The return matrix does not have one row per timestamp.
    ObservationCountMismatch { timestamps: usize, rows: usize },

    /// Fewer than [`Dataset::MIN_OBSERVATIONS`] observations. With a single
    /// one, every return equals its own mean, so the variance of any portfolio
    /// is always 0 and there is no risk to minimize.
    TooFewObservations { found: usize },

    /// The dataset assets are not the configured tickers **in the same order**.
    /// The order matters because it gives meaning to every return column and
    /// portfolio weight.
    TickersDifferFromConfig {
        dataset: Vec<String>,
        config: Vec<String>,
    },

    /// Timestamps are repeated or out of order.
    TimestampsNotIncreasing { previous: i64, current: i64 },

    /// A return is NaN or infinite.
    NonFiniteReturn { asset: String, timestamp: i64 },
}

impl fmt::Display for InvalidExperiment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AssetCountMismatch { assets, columns } => write!(
                formatter,
                "dataset has {assets} assets but {columns} return columns"
            ),
            Self::ObservationCountMismatch { timestamps, rows } => write!(
                formatter,
                "dataset has {timestamps} timestamps but {rows} return rows"
            ),
            Self::TooFewObservations { found } => write!(
                formatter,
                "dataset must contain at least {} return observations, found {found}",
                Dataset::MIN_OBSERVATIONS
            ),
            Self::TickersDifferFromConfig { dataset, config } => write!(
                formatter,
                "dataset assets {dataset:?} differ from the configured tickers {config:?} \
                 (the order must match too)"
            ),
            Self::TimestampsNotIncreasing { previous, current } => write!(
                formatter,
                "dataset timestamps must be strictly increasing, found {current} after {previous}"
            ),
            Self::NonFiniteReturn { asset, timestamp } => write!(
                formatter,
                "return of {asset} at timestamp {timestamp} is not finite"
            ),
        }
    }
}

impl std::error::Error for InvalidExperiment {}

/// Stores an experiment and the return matrix it uses, and returns its id.
///
/// Both are written in a single transaction, committed before returning: on
/// any error, neither the experiment nor any row of its matrix remains.
///
/// The dataset statistics, the configuration JSON (without credentials), and
/// the algorithm version are obtained here rather than received, so they
/// cannot contradict the dataset, the settings, or the running binary.
///
/// Each `experiment_returns` row carries the timestamp of the **final** price
/// of its returns (see [`Dataset::timestamps`]). `dataset_start` and
/// `dataset_end` are the first and last of those timestamps; the requested
/// date range is kept in `config`.
///
/// # Arguments
///
/// * `pool` - PostgreSQL connection pool.
/// * `name` - Experiment name; it does not need to be unique.
/// * `description` - Optional free text.
/// * `dataset` - Return matrix the experiment uses.
/// * `settings` - Effective settings, with any CLI override already applied.
///
/// # Errors
///
/// Returns an error if:
/// - The dataset is not valid or does not match the settings; the error is an
///   [`InvalidExperiment`] and the database is not used.
/// - The statistics cannot be computed or a timestamp is out of range.
/// - Any database operation fails; the original [`sqlx::Error`] is kept.
pub async fn create_experiment(
    pool: &PgPool,
    name: &str,
    description: Option<&str>,
    dataset: &Dataset,
    settings: &Settings,
) -> Result<i64> {
    validate(dataset, settings)?;

    let stats = DatasetStats::from_dataset(dataset, settings.dataset.periods_per_year)
        .context("failed to compute the dataset statistics")?;
    let start = OffsetDateTime::from_unix_timestamp(stats.first_timestamp)
        .context("first dataset timestamp is out of range")?;
    let end = OffsetDateTime::from_unix_timestamp(stats.last_timestamp)
        .context("last dataset timestamp is out of range")?;
    let n_observations = i32::try_from(stats.n_observations)
        .context("too many observations to store in an experiment")?;
    let stats = serde_json::to_value(&stats).context("failed to serialize dataset statistics")?;

    let mut tx = pool
        .begin()
        .await
        .context("failed to start the experiment transaction")?;

    let experiment_id: i64 = sqlx::query_scalar(
        "INSERT INTO experiments
            (name, description, tickers, dataset_start, dataset_end, n_observations,
             dataset_stats, config, algorithm_version)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING id",
    )
    .bind(name)
    .bind(description)
    .bind(&dataset.assets)
    .bind(start)
    .bind(end)
    .bind(n_observations)
    .bind(stats)
    .bind(settings.effective_config_json())
    .bind(algorithm_version())
    .fetch_one(&mut *tx)
    .await
    .context("failed to insert the experiment")?;

    let batches = dataset.timestamps.chunks(RETURN_ROWS_PER_INSERT).zip(
        dataset
            .returns
            .axis_chunks_iter(Axis(0), RETURN_ROWS_PER_INSERT),
    );
    for (timestamps, returns) in batches {
        let mut query = QueryBuilder::<Postgres>::new(
            "INSERT INTO experiment_returns (experiment_id, timestamp, returns) ",
        );
        query.push_values(
            timestamps.iter().zip(returns.rows()),
            |mut row, (timestamp, returns)| {
                row.push_bind(experiment_id)
                    .push_bind(*timestamp)
                    .push_bind(returns.to_vec());
            },
        );
        query
            .build()
            .execute(&mut *tx)
            .await
            .context("failed to insert the return matrix")?;
    }

    tx.commit()
        .await
        .context("failed to commit the experiment")?;
    Ok(experiment_id)
}

/// Checks everything the schema cannot check, or would report less clearly.
///
/// [`Dataset::new`] already enforces part of it, but the fields of a
/// [`Dataset`] are public and may have changed since.
fn validate(dataset: &Dataset, settings: &Settings) -> Result<()> {
    let (rows, columns) = dataset.returns.dim();
    ensure!(
        dataset.assets.len() == columns,
        InvalidExperiment::AssetCountMismatch {
            assets: dataset.assets.len(),
            columns,
        }
    );
    ensure!(
        dataset.timestamps.len() == rows,
        InvalidExperiment::ObservationCountMismatch {
            timestamps: dataset.timestamps.len(),
            rows,
        }
    );
    ensure!(
        rows >= Dataset::MIN_OBSERVATIONS,
        InvalidExperiment::TooFewObservations { found: rows }
    );
    ensure!(
        dataset.assets == settings.dataset.tickers,
        InvalidExperiment::TickersDifferFromConfig {
            dataset: dataset.assets.clone(),
            config: settings.dataset.tickers.clone(),
        }
    );
    for pair in dataset.timestamps.windows(2) {
        ensure!(
            pair[0] < pair[1],
            InvalidExperiment::TimestampsNotIncreasing {
                previous: pair[0],
                current: pair[1],
            }
        );
    }
    for ((row, column), value) in dataset.returns.indexed_iter() {
        ensure!(
            value.is_finite(),
            InvalidExperiment::NonFiniteReturn {
                asset: dataset.assets[column].clone(),
                timestamp: dataset.timestamps[row],
            }
        );
    }
    Ok(())
}
