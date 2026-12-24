# PSO cryptocurrency

Cryptocurrency portfolio optimization with **Particle Swarm Optimization (PSO)**.
This is a terminal project for Ingeniería en Computación at UAM Cuajimalpa.

The optimizer looks for long-only, fully invested portfolios (`w ≥ 0`, `Σw = 1`)
that minimize risk subject to a target expected return. Sweeping that target
across its feasible range traces an approximate efficient frontier. The project
compares a small set of PSO configurations (risk measure × velocity model) on
the same data, using reproducible, seeded runs.

> **Status:** work in progress. See [`docs/ROADMAP.md`](docs/ROADMAP.md) for the
> current focus and next steps.

## Stack

- **Rust** (edition 2024): data pipeline and optimizer (`pso-crypto` CLI)
- **PostgreSQL 17**: market prices, experiments, and run results
- **Metabase**: quick exploration of the database
- **Quarto** (planned): analysis dashboard and final report
- **Nix + direnv**: development shell; **just**: command shortcuts

## Getting started

Requirements: Nix (with flakes) and direnv, or a manual install of Rust,
PostgreSQL client tools, `sqlx-cli`, Docker Compose, `just`, and OpenBLAS.

```sh
cp .env.example .env                 # set real PostgreSQL credentials
cp config.example.toml config.toml   # local run configuration (not tracked)
printf 'use flake\ndotenv_if_exists\n' > .envrc
direnv allow                         # enters the Nix shell and exports .env

just up                              # start PostgreSQL + Metabase
just migrate                         # apply database migrations
just dev-update                      # download market data for config.toml tickers
just dev-bound                       # show the feasible target-return range
just dev-single                      # run one seeded PSO optimization and store it
```

The binary does not read `.env` by itself; `DATABASE_URL` must be in the
environment (direnv takes care of this). Metabase is available at
<http://localhost:3000>.

## Usage

```text
pso-crypto [--config <path>] <command>

  update-db                 Download market data from Yahoo Finance and store it
  target-bounds             Print min/max target return for the configured dataset
  optimize-single-test      Run one PSO optimization and store it
      -t, --target-return   Override single_test.target_return
      -s, --seed            Override pso.seed
```

Configuration lives in `config.toml`, a local untracked copy of
`config.example.toml`: tickers and date range, swarm size, iterations, seed, fitness (penalty and risk measure),
and velocity model. Any value can be overridden with `APP__SECTION__KEY`
environment variables.

## Commands

| Command | Description |
|---|---|
| `just up` / `just down` | Start / stop the containers |
| `just nuke` | Remove containers **and volumes** (deletes all data; asks for confirmation) |
| `just migrate` | Apply sqlx migrations |
| `just migrate-new <name>` | Create a new reversible migration |
| `just reset-db` | Drop and recreate the app database, then reapply migrations |
| `just psql` | Open `psql` on `DATABASE_URL` |
| `just dump-metabase` / `just restore-metabase` | Back up / restore the Metabase configuration |
| `just test` / `just test-db` | Run the tests without / with a database |
| `just doc-open` | Build and open the crate docs (with KaTeX math) |
| `just logs` / `just logs-db` | Follow container logs |

Checks:

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features
```

`cargo test` skips the database tests (`#[ignore]`). Run them with `just test-db`;
they need a running PostgreSQL (`just up`) and `DATABASE_URL`.

## Project layout

```text
src/
├── config.rs            configuration loading and validation
├── market_data/         Yahoo provider, PostgreSQL repository, dataset builder
├── domain/              Dataset, Evaluation, dataset statistics
├── optimizer/pso/       PSO engine, particles, fitness/risk/velocity strategies, run recorder
├── build_info.rs        algorithm version (package version + git hash)
└── main.rs, cli.rs      CLI entry point
migrations/              reversible sqlx migrations
docker/postgres-init/    first-start scripts (creates the Metabase database)
tests/                   integration tests
docs/                    project context, roadmap, notes
```

## Documentation

- [`docs/ROADMAP.md`](docs/ROADMAP.md): status, milestones, session log
- [`docs/PROJECT_CONTEXT.md`](docs/PROJECT_CONTEXT.md): goals, scope, methodology decisions, architecture
- [`docs/NOTES.md`](docs/NOTES.md): migration rules, database tools
- [`docs/REVIEW-2026-11-26.md`](docs/REVIEW-2026-11-26.md): code and methodology review, with open items
- `docs/glossary/` (planned): Quarto glossary, in Spanish
- [`EXPERIMENT-ROADMAP.md`](EXPERIMENT-ROADMAP.md): detailed plan for storing runs and experiments
- [`CHANGELOG.md`](CHANGELOG.md): version history
- API docs: `just doc-open`

## License

[Apache License 2.0](LICENSE)
