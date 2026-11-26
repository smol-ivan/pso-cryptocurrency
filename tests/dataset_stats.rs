use ndarray::array;
use pso_cryptocurrency::domain::{Dataset, DatasetStats, TargetReturnBounds};

/// Means, standard deviations, and covariance use population (ddof = 0) formulas.
#[test]
fn computes_population_statistics() {
    let dataset = Dataset::new(
        vec!["BTC".into(), "ETH".into()],
        vec![100, 200, 300],
        array![[1.0, 2.0], [3.0, 4.0], [5.0, 8.0]],
    );

    let stats = DatasetStats::from_dataset(&dataset, 365.0).unwrap();

    assert_eq!(stats.assets, ["BTC", "ETH"]);
    assert_eq!(stats.n_observations, 3);
    assert_eq!(stats.first_timestamp, 100);
    assert_eq!(stats.last_timestamp, 300);
    assert_eq!(stats.mean_returns, [3.0, 14.0 / 3.0]);
    assert!((stats.std_returns[0] - (8.0 / 3.0_f64).sqrt()).abs() < 1e-12);
    assert!((stats.std_returns[1] - (56.0 / 9.0_f64).sqrt()).abs() < 1e-12);
    assert_eq!(stats.covariance[0][0], 8.0 / 3.0);
    assert_eq!(stats.covariance[0][1], 4.0);
    assert_eq!(stats.covariance[1][0], 4.0);
    assert!((stats.covariance[1][1] - 56.0 / 9.0).abs() < 1e-12);
    assert_eq!(stats.return_type, "simple");
    assert_eq!(stats.periods_per_year, 365.0);
    assert_eq!(
        stats.target_return_bounds,
        TargetReturnBounds {
            min: 3.0,
            max: 14.0 / 3.0
        }
    );
}

#[test]
fn requires_two_observations() {
    let dataset = Dataset::new(vec!["BTC".into()], vec![100], array![[1.0]]);
    assert!(DatasetStats::from_dataset(&dataset, 365.0).is_err());
}
