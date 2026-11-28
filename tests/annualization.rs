use pso_cryptocurrency::domain::annualization::{
    annualized_return, annualized_variance, annualized_volatility,
};

/// Arithmetic convention: returns and variances scale with P, volatility with √P.
#[test]
fn uses_the_arithmetic_convention() {
    assert!((annualized_return(0.01, 365.0) - 3.65).abs() < 1e-12);
    assert!((annualized_variance(0.0004, 365.0) - 0.146).abs() < 1e-12);
    assert!((annualized_volatility(0.0004, 365.0) - (0.146_f64).sqrt()).abs() < 1e-12);
}

/// Annualizing never changes which portfolio is better (it is a positive scaling).
#[test]
fn preserves_order() {
    assert!(annualized_return(0.002, 365.0) > annualized_return(0.001, 365.0));
    assert!(annualized_volatility(0.0003, 252.0) > annualized_volatility(0.0002, 252.0));
}
