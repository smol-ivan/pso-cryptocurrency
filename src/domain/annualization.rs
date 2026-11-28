//! Annualization convention used to **present** results.
//!
//! Everything the optimizer computes is **per period**: returns, expected
//! return, risk, and `target_return` all use the frequency of the dataset
//! (daily for the current data). Annualizing is only for display and reports;
//! it never changes which portfolio is better.
//!
//! The project uses the **arithmetic** convention (the usual one in
//! mean-variance portfolio theory), with $P$ = `periods_per_year`
//! (365 for crypto, about 252 for stocks):
//!
//! $$\bar r_{\text{annual}} = P \, \bar r \qquad
//!   \sigma^2_{\text{annual}} = P \, \sigma^2 \qquad
//!   \sigma_{\text{annual}} = \sqrt{P} \, \sigma$$
//!
//! The compound form $(1 + \bar r)^P - 1$ is **not** used: compounding the
//! arithmetic mean of simple returns overstates growth when returns are
//! volatile, and it would change the shape of the frontier. For example, a
//! daily mean of $0.01$ is $365\,\%$ per year with the arithmetic convention,
//! but would be about $3\,678\,\%$ compounded.

/// Annualizes a per-period expected (mean) return: $P \, \bar r$.
pub fn annualized_return(per_period: f64, periods_per_year: f64) -> f64 {
    per_period * periods_per_year
}

/// Annualizes a per-period variance: $P \, \sigma^2$.
pub fn annualized_variance(per_period: f64, periods_per_year: f64) -> f64 {
    per_period * periods_per_year
}

/// Annualized volatility (standard deviation) from a per-period variance:
/// $\sqrt{P \, \sigma^2}$.
pub fn annualized_volatility(per_period_variance: f64, periods_per_year: f64) -> f64 {
    annualized_variance(per_period_variance, periods_per_year).sqrt()
}
