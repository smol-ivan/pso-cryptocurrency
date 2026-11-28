use std::fmt;

use anyhow::{Context, Result, ensure};
use config::{Config, Environment, File, FileFormat};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::optimizer::pso::{FitnessConfig, VelocityConfig};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct DatabaseConfig {
    #[serde(skip_serializing)]
    pub url: String,
    #[serde(default = "default_max_connections")]
    pub max_connections: u32,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            max_connections: default_max_connections(),
        }
    }
}

impl fmt::Debug for DatabaseConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DatabaseConfig")
            .field("url", &"<redacted>")
            .field("max_connections", &self.max_connections)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetConfig {
    pub tickers: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub start: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub end: OffsetDateTime,
    #[serde(default = "default_periods_per_year")]
    pub periods_per_year: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PsoConfig {
    pub swarm_size: usize,
    pub iterations: usize,
    pub seed: u64,
    #[serde(default)]
    pub fitness: FitnessConfig,
    #[serde(default)]
    pub velocity: VelocityConfig,
}

/// What a run stores besides its result. It does not change the optimization.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct RecordingConfig {
    /// Record every particle at every iteration (`run_particle_iterations`).
    ///
    /// Per-iteration swarm statistics are always recorded. Particle rows are
    /// large (`iterations × swarm_size` per run), so experiments enable them
    /// only for a few representative runs.
    pub particles: bool,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self { particles: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SingleTestConfig {
    /// Minimum expected portfolio return, **per period** (same units as the
    /// dataset returns; daily for daily data). Not annualized: `0.01` means
    /// 1 % per day, about 365 % per year with the arithmetic convention
    /// (see [`crate::domain::annualization`]).
    pub target_return: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default)]
    pub database: DatabaseConfig,
    pub dataset: DatasetConfig,
    pub pso: PsoConfig,
    #[serde(default)]
    pub recording: RecordingConfig,
    pub single_test: SingleTestConfig,
}

impl Settings {
    pub fn new(path: &str) -> Result<Self> {
        let database_url = std::env::var("DATABASE_URL").ok();
        Self::from_sources(path, Environment::with_prefix("APP"), database_url)
    }

    pub fn from_sources(
        path: &str,
        environment: Environment,
        database_url: Option<String>,
    ) -> Result<Self> {
        let settings = Config::builder()
            .add_source(File::new(path, FileFormat::Toml).required(true))
            .add_source(environment.separator("__").try_parsing(true))
            .set_override_option("database.url", database_url)?
            .build()
            .with_context(|| {
                format!(
                    "failed to load configuration from {path} \
                     (create it with `cp config.example.toml config.toml`)"
                )
            })?;

        let settings: Self = settings
            .try_deserialize()
            .context("failed to deserialize application configuration")?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.dataset.tickers.is_empty(),
            "dataset.tickers must not be empty"
        );
        ensure!(
            self.dataset.tickers.iter().all(|ticker| !ticker.is_empty()),
            "dataset.tickers must not contain empty strings"
        );
        let mut unique_tickers = self.dataset.tickers.clone();
        unique_tickers.sort();
        unique_tickers.dedup();
        ensure!(
            unique_tickers.len() == self.dataset.tickers.len(),
            "dataset.tickers must not contain duplicates"
        );
        ensure!(
            self.dataset.start < self.dataset.end,
            "dataset.start must be before dataset.end"
        );
        ensure!(
            self.dataset.periods_per_year.is_finite() && self.dataset.periods_per_year > 0.0,
            "dataset.periods_per_year must be finite and greater than zero"
        );
        ensure!(
            self.pso.swarm_size >= 2,
            "pso.swarm_size must be at least 2"
        );
        ensure!(
            self.pso.iterations >= 1,
            "pso.iterations must be at least 1"
        );
        ensure!(
            i64::try_from(self.pso.seed).is_ok(),
            "pso.seed must be less than or equal to i64::MAX"
        );
        ensure!(
            !self.database.url.trim().is_empty(),
            "DATABASE_URL is not set: define it in .env (loaded by direnv) or export it"
        );
        ensure!(
            self.database.max_connections >= 1,
            "database.max_connections must be at least 1"
        );
        ensure!(
            self.pso.fitness.penalty.is_finite() && self.pso.fitness.penalty >= 0.0,
            "pso.fitness.penalty must be finite and non-negative"
        );
        ensure!(
            self.pso.fitness.eps.is_finite() && self.pso.fitness.eps >= 0.0,
            "pso.fitness.eps must be finite and non-negative"
        );
        ensure!(
            self.pso.velocity_params().c1.is_finite(),
            "pso.velocity.c1 must be finite"
        );
        ensure!(
            self.pso.velocity_params().c2.is_finite(),
            "pso.velocity.c2 must be finite"
        );
        ensure!(
            self.pso.velocity_params().inertia.is_finite(),
            "pso.velocity.inertia must be finite"
        );
        ensure!(
            self.single_test.target_return.is_finite(),
            "single_test.target_return must be finite"
        );
        Ok(())
    }

    pub fn apply_cli_overrides(
        &mut self,
        target_return: Option<f64>,
        seed: Option<u64>,
    ) -> Result<()> {
        if let Some(target_return) = target_return {
            self.single_test.target_return = target_return;
        }
        if let Some(seed) = seed {
            ensure!(
                i64::try_from(seed).is_ok(),
                "CLI --seed must be less than or equal to i64::MAX"
            );
            self.pso.seed = seed;
        }
        self.validate()
    }

    pub fn effective_config_json(&self) -> serde_json::Value {
        serde_json::json!({
            "dataset": self.dataset,
            "pso": self.pso,
            "recording": self.recording,
            "single_test": self.single_test,
        })
    }
}

impl PsoConfig {
    fn velocity_params(&self) -> &crate::optimizer::pso::InertiaParams {
        match &self.velocity {
            VelocityConfig::Inertia(params) => params,
        }
    }
}

fn default_max_connections() -> u32 {
    2
}

fn default_periods_per_year() -> f64 {
    365.0
}
