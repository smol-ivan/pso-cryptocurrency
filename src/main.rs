use clap::Parser;
use ndarray_rand::rand::SeedableRng;
use ndarray_rand::rand::rngs::StdRng;

use pso_cryptocurrency::build_info::algorithm_version;
use pso_cryptocurrency::config::Settings;
use pso_cryptocurrency::domain::annualization::{annualized_return, annualized_volatility};
use pso_cryptocurrency::market_data::repository::save_assets;
use pso_cryptocurrency::market_data::{dataset::build, provider::download};
use pso_cryptocurrency::optimizer::pso::{MemoryRecorder, Pso, RiskConfig};

use anyhow::{Context, Result};
use sqlx::postgres::PgPoolOptions;

mod cli;

use crate::cli::{Cli, Commands};
#[tokio::main]
async fn main() -> Result<()> {
    let args = Cli::parse();
    let mut settings = Settings::new(&args.config)?;
    let command = args.command.unwrap_or(Commands::OptimizeSingleTest {
        target_return: None,
        seed: None,
    });

    if let Commands::OptimizeSingleTest {
        target_return,
        seed,
    } = &command
    {
        settings.apply_cli_overrides(*target_return, *seed)?;
    }

    // TODO: We need a health check to db
    let pool = PgPoolOptions::new()
        .max_connections(settings.database.max_connections)
        .connect(settings.database.url.as_str())
        .await
        .context("failed to connect to the database")?;

    match command {
        Commands::UpdateDb => {
            println!("Applying database update");
            let assets = download(
                settings.dataset.start,
                settings.dataset.end,
                &settings.dataset.tickers,
            )
            .await?;
            save_assets(&pool, &assets).await?;
            println!("Database is updated withour any error");
        }
        Commands::TargetBounds => {
            let dataset = build(
                &pool,
                &settings.dataset.tickers,
                settings.dataset.start,
                settings.dataset.end,
            )
            .await?;
            let bounds = dataset.target_return_bounds()?;
            let periods = settings.dataset.periods_per_year;
            println!("Target return bounds (per period, like target_return)");
            println!("MIN: {}", describe_return(bounds.min, periods));
            println!("MAX: {}", describe_return(bounds.max, periods));
        }

        Commands::OptimizeSingleTest {
            target_return: _,
            seed: _,
        } => {
            let version = algorithm_version();
            println!("Algorithm version: {version}");
            if version.ends_with(".dirty") {
                eprintln!("Warning: the working tree is dirty; this run may not be reproducible.");
            }
            let dataset = build(
                &pool,
                &settings.dataset.tickers,
                settings.dataset.start,
                settings.dataset.end,
            )
            .await?;
            let target_return = settings.single_test.target_return;
            let seed = settings.pso.seed;
            let rng = StdRng::seed_from_u64(seed);

            let mut recorder = MemoryRecorder::new(settings.recording.particles);

            let mut pso = Pso::new(
                settings.pso.fitness.build(),
                settings.pso.velocity.build(),
                dataset.assets.len(),
                settings.pso.swarm_size,
                dataset.returns,
                target_return,
                settings.pso.iterations,
                rng,
            );

            let periods = settings.dataset.periods_per_year;
            println!(
                "Starting PSO optimization with target return: {}, seed: {}",
                describe_return(target_return, periods),
                seed
            );
            let result = pso.optimization(&mut recorder)?;
            println!(
                "Optimization finished after {} iterations with fitness {:?}",
                result.iterations_run, result.best.eval.fitness
            );
            let eval = &result.best.eval;
            println!(
                "  expected return: {}",
                describe_return(eval.expected_return, periods)
            );
            match settings.pso.fitness.risk {
                RiskConfig::Variance => println!(
                    "  risk (variance): {:?} per period (≈ {:.1} % annualized volatility)",
                    eval.risk,
                    100.0 * annualized_volatility(eval.risk, periods)
                ),
            }
            println!("  shortfall:       {:?}", eval.shortfall);
            println!("  penalty:         {:?}", eval.penalty);
            println!("  feasible:        {}", eval.feasible);
            println!("  weights:");
            for (asset, weight) in dataset.assets.iter().zip(result.best.weights.iter()) {
                println!("    {asset:<10} {weight:.6}");
            }
        }
    };

    Ok(())
}

/// Formats a per-period return together with its arithmetic annualization
/// (see [`pso_cryptocurrency::domain::annualization`]).
fn describe_return(per_period: f64, periods_per_year: f64) -> String {
    format!(
        "{per_period:.6} per period (≈ {:.1} % annualized)",
        100.0 * annualized_return(per_period, periods_per_year)
    )
}
