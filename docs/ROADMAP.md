# Roadmap

The single place to see **where the project is and what comes next**.
Update it at the end of every work session.

Status legend: ✅ done · 🔄 in progress · ⏳ next · 💤 later

## Current focus

> **M5: real dataset.**
> M2 and B11 are finished: a run is stored complete and is reproducible, and the
> PSO parameters have a source. Next, choose the period, the source of the
> historical market-cap ranking, and what to do with coins that disappear.
>
> **Working order (decided 2026-12-22):** M2 → review B11 (PSO parameters) →
> M5 (real dataset) → M5b (exact solution) → M3 (sweep) → M4 → M6 → M7 → M8.
> Milestone numbers are kept as labels; the sections below follow this order.

## Milestones

### M0: Foundations ✅
- [x] Rust project, Nix shell, docker compose (Postgres + Metabase), justfile
- [x] Configuration: TOML + env + CLI overrides, with validation
- [x] Download Yahoo data and store it in `market_prices`
- [x] Build an aligned return matrix (`Dataset`), plus target-return bounds

### M1: Core PSO ✅
- [x] PSO with variance risk + penalized fitness + inertia velocity
- [x] Seeded, reproducible runs (tested)
- [x] Swappable strategies, selected from config
- [x] `RunRecorder` with per-iteration and per-particle snapshots
- [x] Crate documentation with KaTeX math
- [x] `algorithm_version()` build metadata

### M2: Persist a single run ✅
Follows `EXPERIMENT-ROADMAP.md`, Phases 2–3.
- [x] Schema migration for the results tables
- [x] Migration: replace `runs_unique_target_seed` with a partial unique index that ignores failed runs, so a failed run can be retried and its record is kept
- [x] Migration: store the return matrix used by each experiment, with its timestamps and asset order (optional: a hash as an extra check)
- [x] Repository: create an experiment with its return matrix (`experiments::create_experiment`)
  - [x] Save the experiment and its return matrix in the same transaction
  - [x] Validate that every returns array has as many values as the experiment has assets
  - [x] Validate that the number of rows matches the dataset observations (`n_observations`)
- [x] Repository: create a run (`running`), insert iterations and particles, finalize the run (`experiments::{create_run, finish_run}`)
- [x] A failed run keeps its `runs` row: the row is committed before optimizing, and `failed` is written outside the rolled-back transaction
- [x] Wire `optimize-single-test` to persist (status `completed` / `failed`)
  - [x] Apply `--seed` and `--target-return` to `Settings` **before** creating the experiment, so the stored configuration is the one that was used
- [x] Validate: compare the DB contents with the CLI output, check row counts, tests (including a failure halfway through the inserts)

### B11: PSO parameters ✅
Review item 11. Details: "PSO parameters" in `PROJECT_CONTEXT.md`.
- [x] Baseline: Clerc & Kennedy (`ω = 0.72984, c1 = c2 = 1.49618`), replacing the uncited `0.8, 0.5, 0.9` *(affects results)*
- [x] Check that they do not fail against the previous values (synthetic data, 3 targets, 30 seeds)
- [x] Shortlist the second velocity model with the baseline in mind: decreasing inertia (see M4)

### M5: Real dataset ⏳
Moved before the sweep: with two assets, a binding target practically fixes the
weights, so tests of λ and convergence say little.
- [x] Selection rule: the 10 largest by market cap at the **start** of the period, excluding stablecoins, wrapped and staked tokens
- [ ] Choose the period (at least two years)
- [ ] Choose the source for the historical market-cap ranking
- [ ] Decide what to do with coins that disappear or have gaps (preferred: exclude them and report it as a limitation)
- [ ] Detect gaps between consecutive timestamps in `dataset::build` (review item 12)
- [ ] Download the data, check for gaps and the number of common observations
- [ ] Repeat the λ verification on this dataset
- [ ] Optional: hold out a later period for out-of-sample evaluation

### M5b: Exact reference solution 💤
- [ ] Discuss with the advisor: why use PSO if an exact solution exists (see "Exact reference" in `PROJECT_CONTEXT.md`)
- [ ] Choose the tool (a Rust solver, or Python/R in the analysis)
- [ ] Minimum variance subject to a target return (QP): optimum and constraint multiplier
- [ ] Minimum CVaR subject to a target return (LP); needs the confidence level α. Required here because the common target grid uses both minimum-risk portfolios
- [ ] Check it against the two-asset closed form and against PSO

### M3: Experiments and target sweep 💤
Follows `EXPERIMENT-ROADMAP.md`, Phases 4–6.
- [ ] **Prerequisite:** resolve review item A5. `.dirty` must count only changes that can affect results (`src/`, `Cargo.toml`, `Cargo.lock`, `build.rs`, `migrations/`), not documentation, and must not be stale
- [ ] Refuse to run a sweep when `algorithm_version` is `.dirty` (`optimize-single-test` only warns; decided 2026-12-24)
- [ ] Experiment runner: one experiment → many runs (targets × seeds)
- [ ] Target-return sweep over the common grid (from the minimum-risk portfolios, **not** the smallest asset mean, to the largest asset mean)
- [ ] Multiple seeds per target
- [ ] Resume a sweep: mark interrupted runs as failed, retry failed runs
- [ ] Record particles only for the first seed of each (configuration, target)
- [ ] Derived `frontier_points` (best feasible run per target)

### M4: Algorithm variants 💤
Goal: two options for each factor.
- [ ] Second risk measure: CVaR (decided); choose α and verify λ for it
- [ ] Second velocity model (candidate: decreasing inertia from 0.9 to 0.4 with our c1 = c2 = 1.49618, not the 2.0 of Shi & Eberhart, see "PSO parameters" in `PROJECT_CONTEXT.md`; the constriction factor is ruled out because it is equivalent to the inertia model, review item 11)
- [ ] Before adding it: move `repair_position` out of `VelocityModel` so every model shares the same repair (review item 21)
- [ ] Decide: include topology (global vs ring) or not
- [ ] Optional: a convergence-based stopping criterion

### M6: Experimental design and execution 💤
- [ ] Fix the design: configurations × targets × seeds (see the proposal below)
- [ ] Check the iteration budget on the real data: convergence curves must flatten before the last iteration (review item 13b)
- [ ] Choose the comparison metrics
- [ ] Run all experiments and store everything

### M7: Analysis (Quarto + Metabase) 💤
- [ ] Set up a Quarto project that reads from PostgreSQL (choose Python or R)
- [ ] Cross-evaluation: compute both risk measures for every final portfolio, from its weights and the stored return matrix
- [ ] Dashboard: frontiers, convergence curves, diversity, weights, variability across seeds
- [ ] Use Metabase for quick exploratory checks

### M8: Report 💤
- [ ] Theoretical framework: portfolio theory, risk measures, PSO
- [ ] Methodology: data, formulation, configurations, experimental design
- [ ] Results and analysis, with figures generated by Quarto
- [ ] Conclusions

### Glossary (Quarto, in Spanish) 💤
In parallel with the other milestones: write each page when its concept comes up.
- [ ] Add Quarto to `flake.nix` and create a minimal project in `docs/glossary/` (ignore its build output)
- [ ] One page per concept: simple explanation, formula, and how it relates to the code
- [ ] Topics: PSO, statistics, risk measures

## Proposed experimental design (draft, not decided)

Keep it to a **2 × 2 factorial**: risk measure {variance, CVaR} × velocity model
{inertia, Y}, with global topology fixed. That gives 4 configurations, which is
enough to show the effect of each factor and whether they interact, without
making the analysis hard. Add topology later only if there is time; it would
turn the design into 2 × 2 × 2 = 8.

For each configuration: the same dataset, the same N target returns, and the
same set of S seeds (for example N = 20, S = 30). Candidate metrics:

- Final risk and expected return per target (the frontier), with both risk measures
- Gap to the exact optimum: PSO fitness − optimal risk
- Feasibility rate
- Variability across seeds (mean ± std, or a boxplot)
- Iterations needed to converge
- Swarm diversity over time

## Housekeeping backlog

- [x] Rewrite `README.md` for the Rust version
- [ ] `.github/copilot-instructions.md` is superseded by `CLAUDE.md` and cites a test that no longer exists; delete it or keep it in sync
- [x] Remove the test migration (`resultados` table); the history was reset because the DB only held re-downloadable data
- [ ] `config.example.toml` uses stocks with `periods_per_year = 365`, which inflates the annualized values (about 252 for stocks); fix it when switching to crypto
- [ ] Code TODOs: non-finite fitness handling, DB health check, dimension validation, ticker validation
- [ ] Work through `docs/REVIEW-2026-11-26.md` (open: 5, B12–B13b, and sections C–D)

## References to verify in the original

These papers were only checked through secondary sources. Read the original
(UAM library) before citing each one in the report, and tick it here.

- [ ] Clerc & Kennedy (2002), "The particle swarm – explosion, stability, and convergence in a multidimensional complex space", IEEE Trans. Evol. Comput. 6(1), 58–73. **Must support:** the formula of χ, and φ₁ = φ₂ = 2.05 giving χ ≈ 0.7298
- [ ] Eberhart & Shi (2000), "Comparing inertia weights and constriction factors in particle swarm optimization", CEC 2000, 84–88. **Must support:** that constriction equals an inertia model with ω = χ and c = 2.05 χ. Check the rounding it uses (secondary sources give both 1.49445 and 1.49618)
- [ ] Bratton & Kennedy (2007), "Defining a standard for particle swarm optimization", IEEE SIS 2007, 120–127. **Must support:** 50 particles, and that its standard uses a ring topology
- [ ] Poli (2009), "Mean and variance of the sampling distribution of particle swarm optimizers during stagnation", IEEE Trans. Evol. Comput. 13(4), 712–721. **Must support:** the stability condition and its assumptions (c1 = c2, stagnation). Its title and pages were not checked either
- [ ] Shi & Eberhart (1999), "Empirical study of particle swarm optimization", CEC 1999, 1945–1950. **Must support:** linear decrease from 0.9 to 0.4 with c1 = c2 = 2.0
- [ ] Rockafellar & Uryasev (2000), "Optimization of conditional value-at-risk", Journal of Risk 2(3), 21–41. **Must support:** that CVaR is convex in the weights and can be minimized with an LP. Its title and pages were not checked either

## Open questions

- Which second velocity model? (candidate: decreasing inertia from 0.9 to 0.4)
- Which confidence level α for CVaR? Needed by M5b.
- Dataset: which period, which historical ranking source, and what to do with coins that disappear?
- Include topology or not?
- Python or R for the Quarto analysis?
- Velocity after repair: keep the intended step (decided), or try projecting v to sum 0 before moving? Possible question for the advisor; decide before generating real data.
- ~~How to choose the penalty `λ`?~~ Decided 2026-11-28: see "Penalty λ" in `PROJECT_CONTEXT.md`.
- ~~Should there be a non-PSO reference?~~ Decided 2026-12-22: the exact solution. **Discuss with the advisor.** Equal weights remain optional.

## Session log

Newest first. One line per session: what changed and where you stopped.

- 2026-12-24: B11 finished: `ω = 0.72984, c1 = c2 = 1.49618` (affects results), checked against the previous values with `examples/compare_inertia_parameters.rs`. Added the list of references to verify. Next: M5, choosing the real dataset.
- 2026-12-24: M2: `optimize-single-test` stores its experiment and run through `experiments::run_single`; a test repeats a run bit by bit using only the database. Decided: sweeps (M3) will require a clean tree, after resolving A5. Validated a real run (AAPL/NVDA, version `0.2.0+53a56c6`): the CLI output matches `runs`, with 100 consecutive iterations from 0 and 50 particles in each. **M2 finished.** Next: B11 (PSO parameters).
- 2026-12-23: M2: `create_run` and `finish_run` store a run with all its records, or mark it `failed`. A run that misses the target is `completed` and infeasible; non-finite final values fail the run. Documented what `NULL` means in each column. Next: connect `optimize-single-test`.
- 2026-12-23: M2: `experiments::create_experiment` stores an experiment and its return matrix in one transaction, with typed validation errors (`InvalidExperiment`). Documented that each return carries the timestamp of its final price. Next: repository functions for runs.
- 2026-12-22: M2: `runs_unique_active` replaces the unique constraint on `runs`, so failed runs can be retried and are kept; new table `experiment_returns` stores the return matrix; the revert test now runs the real `.down.sql`. Claude now makes the commits (rules in `CLAUDE.md`). Next: repository function that creates an experiment with its matrix.
- 2026-12-22: Documentation-only session after a break: brought the docs in line with each other and the code. Decided: working order, dataset selection rule, exact reference, CVaR, common target grid, cross-evaluation, run lifecycle and retries (partial unique index), stored return matrix, glossary in Spanish. Reopened review item 5. Next: M2, starting with the partial unique index in the results migration.
- 2026-11-28: Review B6, B7 decided: sweep from μ_GMV (not min asset mean); λ = 50 kept with a verification procedure. CLI: negative `-t`, full best-solution output. B8: units are per period, arithmetic annualization convention (`domain::annualization`), CLI shows annualized values. Logged the dataset-gaps concern (review item 12). B9: keep velocity as the intended step (documented; repair alters ~100 % of steps, velocity ≈ 25 % off actual movement). B10: initialization switched to Dirichlet(1) (affects results; tested). Logged iteration-budget concern (13b). Next: review B11 (PSO parameters).
- 2026-11-27: Review A3, A4 done: `[recording] particles` option, `runs.particles_recorded`, unique (experiment, target, seed); edited the results migration (run `just reset-db` + `just dev-update`). Section A complete; next: section B (methodology) or start M2.
- 2026-11-26: Review A1, A2, A5 done: dataset validation (no panic or fake zero fitness on empty data); `RunResult.best` is a `BestSolution { weights, eval }`; `config.toml` untracked (copy from `config.example.toml`). Next: review item A3 (particle-row volume).
- 2026-11-26: Review break: wrote `docs/REVIEW-2026-11-26.md` (technical, methodological, rustdoc findings). Moved all tests to `tests/`, added determinism + analytic min-variance tests, `just test` / `just test-db`. Code behavior unchanged.
- 2026-11-26: Rewrote `README.md` for the Rust version.
- 2026-11-26: Fixed "relative URL without a base" (DATABASE_URL was never loaded): direnv now loads `.env`, empty URL fails validation, dropped unused `dotenv` crate. Added `just nuke`.
- 2026-11-25: Removed the test migration `20261028224604_setup_inicial_prueba`; added `docs/NOTES.md` (migration rules, DB tools). Run `just reset-db` + `just dev-update` locally.
- 2026-11-25: Added `CLAUDE.md`, `docs/PROJECT_CONTEXT.md`, and this roadmap. Code unchanged; next step is M2 persistence.
