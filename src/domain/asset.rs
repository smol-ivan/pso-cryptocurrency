use anyhow::{Context, Result, bail, ensure};
use ndarray::Axis;

use crate::domain::TargetReturnBounds;
use crate::domain::types::Quotes;

/// Represents a financial asset along with its historical market quotes.
///
/// The structure stores the asset's identifying information and the
/// historical quotes retrieved for a specific date range.
#[derive(Debug)]
pub struct AssetModel {
    /// Asset ticker symbol.
    pub symbol: String,

    /// Asset name, usually obtained from the data provider.
    pub name: String,

    /// Historical market quotes associated with the asset.
    pub quotes: Quotes,
}

impl AssetModel {
    /// Creates a new asset model.
    ///
    /// # Arguments
    ///
    /// * `symbol` - Asset ticker symbol.
    /// * `name` - Asset name.
    /// * `quotes` - Historical market quotes associated with the asset.
    pub fn new(symbol: String, name: String, quotes: Quotes) -> AssetModel {
        AssetModel {
            symbol,
            name,
            quotes,
        }
    }
}

/// Represents a historical financial dataset prepared for portfolio analysis.
///
/// The dataset contains an ordered list of assets, their corresponding
/// observation timestamps, and a matrix of historical returns.
///
/// The return matrix uses observations as rows and assets as columns.
/// Each column corresponds to an asset at the same position in `assets`.
///
/// A `Dataset` built with [`Dataset::new`] always satisfies:
/// - `timestamps.len()` equals the number of rows of `returns`;
/// - `assets.len()` equals the number of columns of `returns`;
/// - there are at least [`Dataset::MIN_OBSERVATIONS`] observations and one asset;
/// - every return is finite.
#[derive(Debug)]
pub struct Dataset {
    /// Asset ticker symbols in the same order as the return matrix columns.
    pub assets: Vec<String>,

    /// Unix timestamp (seconds) of each return observation: that of the
    /// **final** price of the return. Row `i` of `returns` goes from the
    /// previous price up to the price at `timestamps[i]`, so the first price
    /// has no row.
    pub timestamps: Vec<i64>,

    /// Historical simple returns, with observations as rows and assets as columns.
    pub returns: ndarray::Array2<f64>,
}

impl Dataset {
    /// Minimum number of return observations (rows).
    ///
    /// With a single observation the variance of any portfolio is zero, so
    /// there is nothing to optimize.
    pub const MIN_OBSERVATIONS: usize = 2;

    /// Creates a dataset after checking its invariants.
    ///
    /// # Arguments
    ///
    /// * `assets` - Ordered list of asset ticker symbols.
    /// * `timestamps` - Timestamp of the final price of each return observation.
    /// * `returns` - Two-dimensional matrix of historical returns.
    ///
    /// # Errors
    ///
    /// Returns an error if the shapes of `assets`, `timestamps`, and `returns`
    /// disagree, if there are no assets, if there are fewer than
    /// [`Dataset::MIN_OBSERVATIONS`] observations, or if any return is not finite.
    pub fn new(
        assets: Vec<String>,
        timestamps: Vec<i64>,
        returns: ndarray::Array2<f64>,
    ) -> Result<Self> {
        let (n_observations, n_assets) = returns.dim();
        ensure!(n_assets > 0, "dataset must contain at least one asset");
        ensure!(
            assets.len() == n_assets,
            "dataset has {} assets but {n_assets} return columns",
            assets.len()
        );
        ensure!(
            timestamps.len() == n_observations,
            "dataset has {} timestamps but {n_observations} return rows",
            timestamps.len()
        );
        ensure!(
            n_observations >= Self::MIN_OBSERVATIONS,
            "dataset must contain at least {} return observations, found {n_observations}",
            Self::MIN_OBSERVATIONS
        );
        if let Some(((row, column), value)) =
            returns.indexed_iter().find(|(_, value)| !value.is_finite())
        {
            bail!(
                "return of {} at timestamp {} is not finite ({value})",
                assets[column],
                timestamps[row]
            );
        }

        Ok(Dataset {
            assets,
            timestamps,
            returns,
        })
    }

    /// Calculates the minimum and maximum mean returns among the available assets.
    ///
    /// The mean return is calculated independently for each asset by averaging
    /// its historical observations:
    ///
    /// $$\bar r_i = \frac{1}{T} \sum_{t=1}^{T} R_{i,t}$$
    ///
    /// The bounds are $\min_i \bar r_i$ and $\max_i \bar r_i$. A long-only,
    /// fully invested portfolio cannot have an expected return outside them.
    ///
    /// # Errors
    ///
    /// Returns an error if the dataset has no observations or no assets
    /// (only possible if its public fields were modified after construction).
    pub fn target_return_bounds(&self) -> Result<TargetReturnBounds> {
        let mean_returns = self
            .returns
            .mean_axis(Axis(0))
            .context("cannot compute mean returns of a dataset without observations")?;
        ensure!(
            !mean_returns.is_empty(),
            "cannot compute target return bounds without assets"
        );
        Ok(TargetReturnBounds {
            min: mean_returns.iter().copied().fold(f64::INFINITY, f64::min),
            max: mean_returns
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max),
        })
    }
}
