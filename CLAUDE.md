# CLAUDE.md

Undergraduate terminal project (Ingeniería en Computación, UAM Cuajimalpa):
**cryptocurrency portfolio optimization with Particle Swarm Optimization**,
written in Rust, with PostgreSQL for market data and experiment results, and
Quarto (planned) for the analysis dashboard and the final report.

## Read first

- `docs/ROADMAP.md`: **project status, current focus, next steps**. Start here.
- `docs/PROJECT_CONTEXT.md`: goals, scope, methodology decisions, architecture.
- `docs/NOTES.md`: reference notes (migration rules, DB inspection tools).
- `docs/REPORT_NOTES.md`: justifications and sources for the final report (Spanish).
- `docs/REVIEW-2026-11-26.md`: code and methodology review; some items are still open.
- `EXPERIMENT-ROADMAP.md`: detailed step-by-step plan for persisting runs and
  building experiments (milestones M2–M3 of the main roadmap).

## Working with the user

- The user writes in Spanish; reply in Spanish. Code, comments, and docs are in English.
  Exceptions, in Spanish: `docs/REPORT_NOTES.md` and the Quarto glossary
  (`docs/glossary/`, planned), because they feed the final report, and `CHANGELOG.md`.
- The user is new to data analysis and experimental design: explain the reasoning
  behind recommendations, and prefer the simplest approach that is still rigorous.
- At the end of a work session (or when a milestone step changes), update
  `docs/ROADMAP.md`: tick finished items, rewrite "Current focus", and add a
  one-line entry to the session log. This file is how the user picks the project
  back up after a break.
- Methodology changes (return definition, fitness formula, constraints,
  annualization) affect results: record them in `docs/PROJECT_CONTEXT.md` under
  "Methodology decisions" and in `CHANGELOG.md` with "afecta resultados: sí/no".
- Every methodology decision updates **both** `docs/PROJECT_CONTEXT.md` (the
  technical decision) and `docs/REPORT_NOTES.md` (justification, discarded
  alternatives, sources and their state, report section). New sources go in
  `docs/references.bib`; never invent bibliographic data, mark what is missing.

## Commits and GitHub

- Claude makes the commits: one per task, when the task is finished, and only if
  its tests, `cargo fmt --check` and clippy pass (no new clippy warnings).
- Add files by name (never `git add -A`) and review `git diff --staged` before
  committing.
- Work on the current branch, never directly on `main`.
- Ask the user for confirmation before pushing or creating a PR.
- Never use `push --force` or `reset --hard`, and never rewrite commits that
  were already pushed.
- Use the `gh` CLI for anything related to GitHub.

## Branches

- `revamp` (current work): Rust rewrite. Its history is **unrelated** to `main`.
- `origin/main`: legacy Python/Streamlit version. It is being fully replaced; do
  not port from it unless asked.

## Environment

- `flake.nix` defines the dev shell; direnv loads it and exports `.env` (secrets,
  including `DATABASE_URL`; see `.env.example`). The binary does **not** read
  `.env` itself. `.envrc` (`use flake` + `dotenv_if_exists`) is gitignored:
  recreate it on a fresh clone.
- If a tool or variable is missing, first check whether you are inside the
  environment. If not, run the command with `direnv exec . <command>`.
- If a dependency is missing, propose adding it to `flake.nix` and wait for the
  user's approval. Do not use `apt`, `rustup`, `cargo install`, global
  `pip install`, or `nix profile install`.
- When `flake.nix` changes, include `flake.lock` in the same commit if it changed
  too. Do not run `nix flake update` unless the user asks.
- New files used by the flake must be added to git, or Nix will not see them.

## Commands

`config.toml` is also untracked: create it with `cp config.example.toml config.toml`.
The experiment config is stored in the database, so `config.toml` stays local.
Keep `config.example.toml` valid (a test loads it).

```sh
just up / just down       # PostgreSQL 17 + Metabase (docker compose)
just migrate              # apply sqlx migrations
just dev-update           # download Yahoo data for config.toml tickers -> market_prices
just dev-bound            # print min/max feasible target return for the dataset
just dev-single           # run one seeded PSO optimization and store it
just doc-open             # rustdoc with KaTeX math
cargo test                # all tests live in tests/ (no in-source test modules)
just test-db              # DB tests (#[ignore]); needs `just up` + DATABASE_URL
cargo fmt --check && cargo clippy --all-targets --all-features
```

CLI: `pso-crypto [--config path] {update-db|target-bounds|optimize-single-test [-t TARGET] [-s SEED]}`.

## Architecture (src/)

- `config.rs`: TOML + `APP__...` env overrides + `DATABASE_URL`; `Settings::validate()`.
  `effective_config_json()` excludes the database section (no secrets).
- `market_data/`: `provider/yahoo.rs` (download) → `repository/postgres.rs`
  (transactional upsert on `(symbol, timestamp)`) → `dataset/builder.rs`
  (common timestamps only, simple returns, rows = observations, cols = assets).
- `domain/`: `Dataset`, `Evaluation`, `DatasetStats`, `Weights` type aliases.
- `optimizer/pso/`: `Pso` (one optimization run), `Particle`, strategy traits
  `FitnessFunction` / `RiskMeasure` / `VelocityModel`, built from config enums in
  `config.rs` (`kind = "..."`, snake_case). `RunRecorder` (`MemoryRecorder`,
  `NoopRecorder`) captures per-iteration and per-particle snapshots.
- `experiments/`: the layer above `Pso`. `repository.rs` has `create_experiment`
  (experiment + return matrix, one transaction); `runs.rs` has `create_run` and
  `finish_run` (records + `completed`, or `failed`); `single.rs` has `run_single`,
  which `optimize-single-test` calls.
- `build_info.rs`: `algorithm_version()` = `CARGO_PKG_VERSION+githash[.dirty]`.
- `migrations/`: `market_prices`; `experiments → experiment_returns` (return
  matrix) and `experiments → runs → run_iterations → run_particle_iterations`.

## Invariants

- Asset order: `Dataset.assets[i]` ↔ return column `i` ↔ weight dimension `i`
  ↔ `experiments.tickers[i]`.
- Weights are long-only and fully invested (`w ≥ 0`, `Σw = 1`), enforced by
  `VelocityModel::repair_position`.
- Fitness is minimized; personal bests update only on strict improvement.
- Determinism: all randomness comes from the seeded `StdRng` passed to `Pso`.
  Same seed + config + data ⇒ same result (covered by tests).
- `Pso` handles a single optimization only. Experiments, target sweeps, and
  frontier selection belong to an application layer above it.
- Migrations are timestamped and reversible (`.up.sql` + `.down.sql`). Once real
  experiment results exist, never edit or delete an applied migration (see `docs/NOTES.md`).
- Use `anyhow::Context` / `ensure!` at I/O and validation boundaries; never
  silently substitute data.
