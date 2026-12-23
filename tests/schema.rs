use sqlx::{PgPool, Row};

async fn insert_experiment(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query(
        "INSERT INTO experiments
            (name, tickers, dataset_start, dataset_end, n_observations, dataset_stats, config, algorithm_version)
         VALUES ('test', ARRAY['BTC', 'ETH'], now(), now() + interval '1 day', 2, '{}'::jsonb, '{}'::jsonb, 'test')
         RETURNING id",
    )
    .fetch_one(pool)
    .await
    .map(|row| row.get("id"))
}

async fn insert_run(pool: &PgPool, experiment_id: i64, status: &str) -> Result<i64, sqlx::Error> {
    sqlx::query(
        "INSERT INTO runs
            (experiment_id, seed, target_return, status, finished_at, iterations_requested, particles_recorded)
         VALUES ($1, 42, 0.01, $2, now(), 1, true)
         RETURNING id",
    )
    .bind(experiment_id)
    .bind(status)
    .fetch_one(pool)
    .await
    .map(|row| row.get("id"))
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn rejects_non_finite_completed_results(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    for value in [f64::INFINITY, f64::NAN] {
        let result = sqlx::query(
            "INSERT INTO runs
                (experiment_id, seed, target_return, status, finished_at, iterations_requested, particles_recorded,
                 final_fitness, final_expected_return, final_risk, final_penalty, final_shortfall,
                 final_feasible, final_weights)
             VALUES ($1, 42, 0.01, 'completed', now(), 1, true, $2, 0.0, 0.0, 0.0, 0.0, true, ARRAY[1.0]::double precision[])",
        )
        .bind(experiment_id)
        .bind(value)
        .execute(&pool)
        .await;
        assert!(result.is_err());
    }
    Ok(())
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn rejects_failed_run_without_error(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let result = sqlx::query(
        "INSERT INTO runs
            (experiment_id, seed, target_return, status, finished_at, iterations_requested, particles_recorded)
         VALUES ($1, 42, 0.01, 'failed', now(), 1, true)",
    )
    .bind(experiment_id)
    .execute(&pool)
    .await;
    assert!(result.is_err());
    Ok(())
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn accepts_null_non_finite_iteration_statistics(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let run_id = insert_run(&pool, experiment_id, "running").await?;
    sqlx::query(
        "INSERT INTO run_iterations
            (run_id, iteration, gbest_feasible, gbest_position, gbest_improved,
             dist_to_centroid_mean, pairwise_dist_mean, position_std_per_dim,
             velocity_norm_mean, velocity_norm_max, feasible_count, pbest_improved,
             non_finite_count, elapsed_us)
         VALUES ($1, 0, false, ARRAY[1.0]::double precision[], false,
                 0.0, 0.0, ARRAY[0.0]::double precision[], 0.0, 0.0, 0, 0, 1, 0)",
    )
    .bind(run_id)
    .execute(&pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn rejects_particle_without_parent_iteration(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let run_id = insert_run(&pool, experiment_id, "running").await?;
    let result = sqlx::query(
        "INSERT INTO run_particle_iterations
            (run_id, iteration, particle_id, position, velocity, feasible)
         VALUES ($1, 0, 0, ARRAY[1.0]::double precision[], ARRAY[0.0]::double precision[], false)",
    )
    .bind(run_id)
    .execute(&pool)
    .await;
    assert!(result.is_err());
    Ok(())
}

#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn view_preserves_ticker_order(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let run_id = insert_run(&pool, experiment_id, "running").await?;
    sqlx::query(
        "INSERT INTO run_iterations
            (run_id, iteration, gbest_feasible, gbest_position, gbest_improved,
             dist_to_centroid_mean, pairwise_dist_mean, position_std_per_dim,
             velocity_norm_mean, velocity_norm_max, feasible_count, pbest_improved,
             non_finite_count, elapsed_us)
         VALUES ($1, 0, true, ARRAY[0.25, 0.75]::double precision[], true,
                 0.0, 0.0, ARRAY[0.0, 0.0]::double precision[], 0.0, 0.0, 1, 1, 0, 0)",
    )
    .bind(run_id)
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO run_particle_iterations
            (run_id, iteration, particle_id, position, velocity, feasible)
         VALUES ($1, 0, 0, ARRAY[0.25, 0.75]::double precision[], ARRAY[0.0, 0.0]::double precision[], true)",
    )
    .bind(run_id)
    .execute(&pool)
    .await?;

    let rows = sqlx::query(
        "SELECT ticker, weight FROM run_particle_weights
         WHERE run_id = $1 ORDER BY particle_id, ticker",
    )
    .bind(run_id)
    .fetch_all(&pool)
    .await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get::<String, _>("ticker"), "BTC");
    assert_eq!(rows[1].get::<String, _>("ticker"), "ETH");
    assert_eq!(rows[0].get::<f64, _>("weight"), 0.25);
    assert_eq!(rows[1].get::<f64, _>("weight"), 0.75);
    Ok(())
}

/// Version of the migration that precedes the results tables (`market_prices`).
const MARKET_PRICES_MIGRATION: i64 = 20261101191534;

/// Names of every table, view, and index in the public schema, sorted.
async fn schema_objects(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT relname::text FROM pg_class
         WHERE relnamespace = 'public'::regnamespace AND relkind IN ('r', 'v', 'i')
         ORDER BY relname::text",
    )
    .fetch_all(pool)
    .await
}

/// Runs the real `.down.sql`, then applies the migration again.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn results_migration_reverts_and_reapplies(pool: PgPool) -> Result<(), sqlx::Error> {
    let migrator = sqlx::migrate!("./migrations");
    let before = schema_objects(&pool).await?;
    for name in ["experiments", "experiment_returns", "runs_unique_active"] {
        assert!(before.iter().any(|object| object == name), "missing {name}");
    }

    migrator.undo(&pool, MARKET_PRICES_MIGRATION).await?;
    assert_eq!(
        schema_objects(&pool).await?,
        [
            "_sqlx_migrations",
            "_sqlx_migrations_pkey",
            "market_prices",
            "market_prices_pkey",
        ]
    );

    migrator.run(&pool).await?;
    assert_eq!(schema_objects(&pool).await?, before);
    Ok(())
}

/// Inserts a `running` run with the given seed and target.
async fn insert_run_with(
    pool: &PgPool,
    experiment_id: i64,
    seed: i64,
    target_return: f64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO runs
            (experiment_id, seed, target_return, iterations_requested, particles_recorded)
         VALUES ($1, $2, $3, 1, false)",
    )
    .bind(experiment_id)
    .bind(seed)
    .bind(target_return)
    .execute(pool)
    .await
    .map(|_| ())
}

/// A re-run or resumed sweep cannot store the same (target, seed) twice
/// in one experiment; other seeds, targets, or experiments are fine.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn rejects_duplicate_target_and_seed_in_an_experiment(
    pool: PgPool,
) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let other_experiment_id = insert_experiment(&pool).await?;

    insert_run_with(&pool, experiment_id, 1, 0.01).await?;
    insert_run_with(&pool, experiment_id, 2, 0.01).await?;
    insert_run_with(&pool, experiment_id, 1, 0.02).await?;
    insert_run_with(&pool, other_experiment_id, 1, 0.01).await?;

    let duplicate = insert_run_with(&pool, experiment_id, 1, 0.01).await;
    assert!(duplicate.is_err());
    Ok(())
}

/// The writer must state whether particles were recorded; there is no default.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn requires_explicit_particles_recorded(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let result = sqlx::query(
        "INSERT INTO runs (experiment_id, seed, target_return, iterations_requested)
         VALUES ($1, 42, 0.01, 1)",
    )
    .bind(experiment_id)
    .execute(&pool)
    .await;
    assert!(result.is_err());
    Ok(())
}

/// Inserts a run with a fixed (target, seed) and every column its status needs.
async fn insert_attempt(
    pool: &PgPool,
    experiment_id: i64,
    status: &str,
) -> Result<i64, sqlx::Error> {
    let sql = match status {
        "running" => {
            "INSERT INTO runs
                (experiment_id, seed, target_return, status, iterations_requested, particles_recorded)
             VALUES ($1, 42, 0.01, 'running', 1, false)
             RETURNING id"
        }
        "failed" => {
            "INSERT INTO runs
                (experiment_id, seed, target_return, status, finished_at, iterations_requested, particles_recorded,
                 error_message)
             VALUES ($1, 42, 0.01, 'failed', now(), 1, false, 'boom')
             RETURNING id"
        }
        "completed" => {
            "INSERT INTO runs
                (experiment_id, seed, target_return, status, finished_at, iterations_requested, particles_recorded,
                 final_fitness, final_expected_return, final_risk, final_penalty, final_shortfall,
                 final_feasible, final_weights)
             VALUES ($1, 42, 0.01, 'completed', now(), 1, false,
                 0.0, 0.0, 0.0, 0.0, 0.0, true, ARRAY[0.5, 0.5]::double precision[])
             RETURNING id"
        }
        other => panic!("unknown run status {other}"),
    };
    sqlx::query(sql)
        .bind(experiment_id)
        .fetch_one(pool)
        .await
        .map(|row| row.get("id"))
}

/// Every run of the experiment as (id, status, error_message), oldest first.
async fn attempts(
    pool: &PgPool,
    experiment_id: i64,
) -> Result<Vec<(i64, String, Option<String>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, status, error_message FROM runs WHERE experiment_id = $1 ORDER BY id",
    )
    .bind(experiment_id)
    .fetch_all(pool)
    .await
}

/// Failed attempts do not block a retry, and each one keeps its own row.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn failed_run_can_be_retried_and_is_kept(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let first = insert_attempt(&pool, experiment_id, "failed").await?;
    let second = insert_attempt(&pool, experiment_id, "failed").await?;
    let third = insert_attempt(&pool, experiment_id, "completed").await?;

    let boom = Some("boom".to_string());
    assert_eq!(
        attempts(&pool, experiment_id).await?,
        [
            (first, "failed".to_string(), boom.clone()),
            (second, "failed".to_string(), boom),
            (third, "completed".to_string(), None),
        ]
    );
    Ok(())
}

/// A running or completed run blocks another one with the same target and seed.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn running_or_completed_run_cannot_be_duplicated(pool: PgPool) -> Result<(), sqlx::Error> {
    for existing in ["running", "completed"] {
        for duplicate in ["running", "completed"] {
            let experiment_id = insert_experiment(&pool).await?;
            insert_attempt(&pool, experiment_id, existing).await?;

            let error = insert_attempt(&pool, experiment_id, duplicate)
                .await
                .expect_err("the duplicate must be rejected");
            assert_eq!(
                error.as_database_error().and_then(|e| e.constraint()),
                Some("runs_unique_active"),
                "{existing} then {duplicate}: {error}"
            );
        }
    }
    Ok(())
}

/// Marking a running run as failed frees its (target, seed) for a retry.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn running_run_that_fails_can_be_retried(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let first = insert_attempt(&pool, experiment_id, "running").await?;
    sqlx::query(
        "UPDATE runs SET status = 'failed', finished_at = now(), error_message = 'interrupted'
         WHERE id = $1",
    )
    .bind(first)
    .execute(&pool)
    .await?;

    let second = insert_attempt(&pool, experiment_id, "running").await?;
    assert_eq!(
        attempts(&pool, experiment_id).await?,
        [
            (first, "failed".to_string(), Some("interrupted".to_string())),
            (second, "running".to_string(), None),
        ]
    );
    Ok(())
}

/// Stores one row of an experiment's return matrix.
async fn insert_returns(
    pool: &PgPool,
    experiment_id: i64,
    timestamp: i64,
    returns: &[Option<f64>],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO experiment_returns (experiment_id, timestamp, returns) VALUES ($1, $2, $3)",
    )
    .bind(experiment_id)
    .bind(timestamp)
    .bind(returns)
    .execute(pool)
    .await
    .map(|_| ())
}

/// The matrix is read back bit by bit, with rows by timestamp and columns in
/// ticker order.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn returns_are_read_back_identical_and_in_order(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    // Values that lose bits if they go through text or a narrower type.
    let expected: [(i64, [f64; 2]); 3] = [
        (1_704_153_600, [0.1 + 0.2, -1.0 / 3.0]),
        (1_704_240_000, [f64::MIN_POSITIVE, -0.0]),
        (1_704_326_400, [1.0 + f64::EPSILON, -1e-17]),
    ];
    // Insertion order must not matter.
    for index in [2, 0, 1] {
        let (timestamp, row) = expected[index];
        insert_returns(&pool, experiment_id, timestamp, &row.map(Some)).await?;
    }

    let stored: Vec<(i64, Vec<f64>)> = sqlx::query_as(
        "SELECT timestamp, returns FROM experiment_returns
         WHERE experiment_id = $1 ORDER BY timestamp",
    )
    .bind(experiment_id)
    .fetch_all(&pool)
    .await?;

    // Compare bits: `==` would accept 0.0 in place of -0.0.
    let bits = |row: &[f64]| row.iter().map(|value| value.to_bits()).collect::<Vec<_>>();
    let stored: Vec<_> = stored.iter().map(|(t, row)| (*t, bits(row))).collect();
    let expected: Vec<_> = expected.iter().map(|(t, row)| (*t, bits(row))).collect();
    assert_eq!(stored, expected);
    Ok(())
}

/// A timestamp appears once per experiment; other experiments can use it too.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn rejects_repeated_timestamp_in_an_experiment(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let other_experiment_id = insert_experiment(&pool).await?;
    let row = [Some(0.01), Some(0.02)];
    insert_returns(&pool, experiment_id, 1, &row).await?;
    insert_returns(&pool, experiment_id, 2, &row).await?;
    insert_returns(&pool, other_experiment_id, 1, &row).await?;

    let error = insert_returns(&pool, experiment_id, 1, &row)
        .await
        .expect_err("the repeated timestamp must be rejected");
    assert_eq!(
        error.as_database_error().and_then(|e| e.constraint()),
        Some("experiment_returns_pkey"),
        "{error}"
    );
    Ok(())
}

/// Empty rows and missing or non-finite returns never reach the database.
#[sqlx::test(migrations = "./migrations")]
#[ignore]
async fn rejects_empty_or_non_finite_returns(pool: PgPool) -> Result<(), sqlx::Error> {
    let experiment_id = insert_experiment(&pool).await?;
    let cases: [(&[Option<f64>], &str); 5] = [
        (&[], "experiment_returns_not_empty"),
        (&[Some(0.01), None], "experiment_returns_finite"),
        (&[Some(0.01), Some(f64::NAN)], "experiment_returns_finite"),
        (
            &[Some(f64::INFINITY), Some(0.01)],
            "experiment_returns_finite",
        ),
        (
            &[Some(f64::NEG_INFINITY), Some(0.01)],
            "experiment_returns_finite",
        ),
    ];
    for (returns, constraint) in cases {
        let error = insert_returns(&pool, experiment_id, 1, returns)
            .await
            .expect_err("invalid returns must be rejected");
        assert_eq!(
            error.as_database_error().and_then(|e| e.constraint()),
            Some(constraint),
            "{returns:?}: {error}"
        );
    }
    Ok(())
}
