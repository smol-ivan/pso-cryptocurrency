mod support;

use std::collections::HashMap;

use config::Environment;
use pso_cryptocurrency::config::{RecordingConfig, Settings};
use pso_cryptocurrency::optimizer::pso::{
    FitnessConfig, InertiaParams, RiskConfig, VelocityConfig,
};

use support::{FULL_TOML, MINIMAL_TOML, load_toml};

/// Invalidates one field of an otherwise valid configuration.
type Mutation = fn(&mut Settings);

fn clean_environment() -> Environment {
    Environment::with_prefix("APP")
        .separator("__")
        .try_parsing(true)
}

/// The complete TOML shape maps to the expected values and tagged variants.
#[test]
fn deserializes_full_configuration() {
    let settings = load_toml(FULL_TOML, clean_environment(), Some("postgres://secret")).unwrap();

    assert_eq!(settings.database.max_connections, 5);
    assert_eq!(settings.database.url, "postgres://secret");
    assert_eq!(settings.dataset.tickers, ["AAPL", "NVDA"]);
    assert_eq!(settings.dataset.periods_per_year, 365.0);
    assert_eq!(settings.pso.swarm_size, 45);
    assert_eq!(settings.pso.fitness.penalty, 75.0);
    assert!(!settings.recording.particles);
    assert_eq!(settings.pso.fitness.risk, RiskConfig::Variance);
    assert_eq!(
        settings.pso.velocity,
        VelocityConfig::Inertia(InertiaParams {
            c1: 0.6,
            c2: 1.1,
            inertia: 0.7,
        })
    );
}

/// Omitting optional component sections uses each component's documented defaults.
#[test]
fn uses_defaults_for_minimal_configuration() {
    let settings = load_toml(MINIMAL_TOML, clean_environment(), Some("postgres://db")).unwrap();

    assert_eq!(settings.database.max_connections, 2);
    assert_eq!(settings.pso.fitness, FitnessConfig::default());
    assert_eq!(settings.pso.velocity, VelocityConfig::default());
    assert_eq!(settings.recording, RecordingConfig::default());
    assert!(settings.recording.particles);
}

/// Tagged enums reject unsupported component kinds instead of silently falling back.
#[test]
fn rejects_unknown_kind() {
    let text = MINIMAL_TOML.replace(
        "[single_test]",
        "[pso.velocity]\nkind = \"unknown\"\n\n[single_test]",
    );
    let error = load_toml(&text, clean_environment(), Some("postgres://db")).unwrap_err();

    assert!(error.to_string().contains("deserialize"));
}

/// Explicit environment sources make this test deterministic and avoid unsafe `set_var`.
#[test]
fn applies_environment_overrides_without_process_mutation() {
    let mut values = HashMap::new();
    values.insert("APP__PSO__SWARM_SIZE".to_owned(), "50".to_owned());
    values.insert(
        "APP__PSO__FITNESS__RISK__KIND".to_owned(),
        "variance".to_owned(),
    );
    let environment = Environment::with_prefix("APP")
        .separator("__")
        .try_parsing(true)
        .source(Some(values));

    let settings = load_toml(MINIMAL_TOML, environment, Some("postgres://db")).unwrap();
    assert_eq!(settings.pso.swarm_size, 50);
    assert_eq!(settings.pso.fitness.risk, RiskConfig::Variance);
}

/// Effective-run JSON excludes database credentials, while Debug redacts them.
#[test]
fn effective_json_and_debug_redact_database() {
    let settings = load_toml(FULL_TOML, clean_environment(), Some("postgres://secret")).unwrap();
    let json = settings.effective_config_json();

    assert!(json.get("database").is_none());
    assert!(!json.to_string().contains("postgres://secret"));
    assert!(!format!("{settings:?}").contains("postgres://secret"));
    assert!(format!("{settings:?}").contains("<redacted>"));
}

/// The JSON is stored in `experiments.config`, so no part of `DATABASE_URL` may
/// reach it. The exact list of sections makes any new one a deliberate choice.
#[test]
fn effective_json_contains_only_reviewed_sections_and_no_credentials() {
    let url = "postgres://db_user:db_password@db.internal:6543/db_name";
    let settings = load_toml(FULL_TOML, clean_environment(), Some(url)).unwrap();
    assert_eq!(settings.database.url, url);

    let json = settings.effective_config_json();
    let mut sections: Vec<_> = json.as_object().unwrap().keys().collect();
    sections.sort();
    assert_eq!(sections, ["dataset", "pso", "recording", "single_test"]);

    let text = json.to_string();
    for secret in ["db_user", "db_password", "db.internal", "6543", "db_name"] {
        assert!(!text.contains(secret), "{secret} leaked into {text}");
    }
}

/// Loading a temporary file proves the configured path is not hardcoded to `config.toml`.
#[test]
fn loads_a_non_default_path() {
    assert!(load_toml(MINIMAL_TOML, clean_environment(), Some("postgres://db")).is_ok());
}

#[test]
fn example_configuration_loads_with_production_loader() {
    let settings = load_toml(
        include_str!("../config.example.toml"),
        clean_environment(),
        Some("postgres://db"),
    )
    .unwrap();
    assert_eq!(settings.dataset.periods_per_year, 365.0);
}

#[test]
fn rejects_unknown_configuration_fields() {
    let text = MINIMAL_TOML.replace("[single_test]", "swarm_sise = 99\n\n[single_test]");
    let error = load_toml(&text, clean_environment(), Some("postgres://db")).unwrap_err();
    assert!(format!("{error:?}").contains("unknown field"));
}

#[test]
fn cli_overrides_are_reflected_in_effective_json() {
    let mut settings = load_toml(MINIMAL_TOML, clean_environment(), Some("postgres://db")).unwrap();
    settings.apply_cli_overrides(Some(0.25), Some(123)).unwrap();
    let json = settings.effective_config_json();

    assert_eq!(json["single_test"]["target_return"], 0.25);
    assert_eq!(json["pso"]["seed"], 123);
    assert_eq!(json["recording"]["particles"], true);
}

/// Every validation rule has a focused invalid mutation.
#[test]
fn validates_all_required_constraints() {
    let cases: Vec<(&str, Mutation)> = vec![
        ("empty tickers", |s| s.dataset.tickers.clear()),
        ("empty ticker", |s| s.dataset.tickers[0].clear()),
        ("duplicate ticker", |s| s.dataset.tickers.push("BTC".into())),
        ("invalid dates", |s| s.dataset.end = s.dataset.start),
        ("invalid periods per year", |s| {
            s.dataset.periods_per_year = 0.0
        }),
        ("small swarm", |s| s.pso.swarm_size = 1),
        ("zero iterations", |s| s.pso.iterations = 0),
        ("empty database url", |s| s.database.url.clear()),
        ("blank database url", |s| s.database.url = "  ".into()),
        ("zero connections", |s| s.database.max_connections = 0),
        ("negative penalty", |s| s.pso.fitness.penalty = -1.0),
        ("non-finite penalty", |s| s.pso.fitness.penalty = f64::NAN),
        ("negative eps", |s| s.pso.fitness.eps = -1.0),
        ("non-finite eps", |s| s.pso.fitness.eps = f64::INFINITY),
        ("non-finite c1", |s| velocity_params_mut(s).c1 = f64::NAN),
        ("non-finite c2", |s| {
            velocity_params_mut(s).c2 = f64::INFINITY
        }),
        ("non-finite inertia", |s| {
            velocity_params_mut(s).inertia = f64::NEG_INFINITY
        }),
        ("non-finite target", |s| {
            s.single_test.target_return = f64::NAN
        }),
        ("seed too large", |s| {
            s.pso.seed = u64::try_from(i64::MAX).unwrap() + 1
        }),
    ];

    for (name, mutate) in cases {
        let mut settings =
            load_toml(MINIMAL_TOML, clean_environment(), Some("postgres://db")).unwrap();
        mutate(&mut settings);
        assert!(settings.validate().is_err(), "{name} should be rejected");
    }

    let mut settings = load_toml(MINIMAL_TOML, clean_environment(), Some("postgres://db")).unwrap();
    assert!(
        settings
            .apply_cli_overrides(None, Some(u64::try_from(i64::MAX).unwrap() + 1))
            .is_err()
    );
}

fn velocity_params_mut(settings: &mut Settings) -> &mut InertiaParams {
    match &mut settings.pso.velocity {
        VelocityConfig::Inertia(params) => params,
    }
}

/// Strategy builders report the documented default parameters.
#[test]
fn default_component_builders_preserve_effective_parameters() {
    assert_eq!(
        FitnessConfig::default().build().params(),
        serde_json::json!({
            "penalty": 50.0,
            "eps": 1e-6,
            "risk": {
                "name": "variance",
                "params": {},
            },
        })
    );
    assert_eq!(
        VelocityConfig::default().build().params(),
        serde_json::json!({
            "c1": 1.49618,
            "c2": 1.49618,
            "inertia": 0.72984,
        })
    );
}

/// The defaults are the constriction coefficients of Clerc & Kennedy (2002)
/// for $\varphi_1 = \varphi_2 = 2.05$, written as an inertia model:
///
/// $$\chi = \frac{2}{\left|2 - \varphi - \sqrt{\varphi^2 - 4\varphi}\right|},
/// \qquad \omega = \chi, \quad c_1 = c_2 = 2.05\,\chi$$
#[test]
fn default_inertia_parameters_come_from_the_constriction_formula() {
    let phi: f64 = 2.05 + 2.05;
    let chi = 2.0 / (2.0 - phi - (phi * phi - 4.0 * phi).sqrt()).abs();
    let params = InertiaParams::default();

    // Rounded to five decimals.
    assert!((params.inertia - chi).abs() < 5e-6, "chi = {chi}");
    assert!((params.c1 - 2.05 * chi).abs() < 5e-6);
    assert_eq!(params.c1, params.c2);

    // Poli's (2009) stability condition; this form requires c1 = c2.
    let w = params.inertia;
    let limit = 24.0 * (1.0 - w * w) / (7.0 - 5.0 * w);
    assert!(w.abs() < 1.0 && params.c1 + params.c2 < limit, "{limit}");
}

/// The example must not drift from the documented defaults.
#[test]
fn example_configuration_uses_the_default_velocity() {
    let settings = load_toml(
        include_str!("../config.example.toml"),
        clean_environment(),
        Some("postgres://db"),
    )
    .unwrap();
    assert_eq!(settings.pso.velocity, VelocityConfig::default());
}
