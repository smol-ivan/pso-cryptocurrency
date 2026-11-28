/// Result of evaluating one portfolio against a target return.
///
/// All values are **per period** (the frequency of the dataset, daily for the
/// current data). See [`crate::domain::annualization`] to present them per year.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    /// Value minimized by the PSO: `risk + penalty`.
    pub fitness: f64,
    /// Mean of the portfolio returns, per period.
    pub expected_return: f64,
    /// Risk of the portfolio returns, in the units of the risk measure
    /// (variance: per-period return squared).
    pub risk: f64,
    /// Penalty added to the risk: `λ · shortfall`.
    pub penalty: f64,
    /// How far the expected return falls below the target:
    /// `max(0, target_return − expected_return)`, per period.
    pub shortfall: f64,
    /// `shortfall ≤ eps` and the fitness is finite.
    pub feasible: bool,
}

impl Default for Evaluation {
    /// Placeholder for a particle that has no being evaluated yet.
    ///
    /// Only 'fitness' is meaningful (INFINITY, so any real evaluation
    /// improves on it.). The remaining fields are NaN to mark them unknown.
    fn default() -> Self {
        Evaluation {
            fitness: f64::INFINITY,
            expected_return: f64::NAN,
            risk: f64::NAN,
            penalty: f64::NAN,
            shortfall: f64::NAN,
            feasible: false,
        }
    }
}
