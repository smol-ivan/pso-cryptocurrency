# Experiment roadmap

This is the working order for turning the current single PSO run into a
reproducible experiment system. Keep each step small and verify it before
starting the next one.

## Current state

- The PSO accepts a `RunRecorder`.
- `MemoryRecorder` stores one record per iteration and, optionally, one record
  per particle per iteration.
- `RunResult` contains the best solution (`BestSolution { weights, eval }`),
  iteration count, evaluation count, duration, and stop reason.
- `optimize-single-test` runs one optimization and prints a small result.
- `experiments::create_experiment` stores an experiment with its return matrix,
  but the CLI does not call it yet. Nothing from the recorder or `RunResult` is
  stored in PostgreSQL.

## Phase 1: Make one run reliable

Goal: run the optimizer once and have a result that can be inspected and
reproduced.

- [x] Confirm the configured data exists in PostgreSQL.
- [x] Run `just dev-update`.
- [x] Run `just dev-bound` and record the available target-return range.
- [x] Run `just dev-single` with a known seed and target return.
- [x] Confirm that the run completes with the expected number of iterations.
- [x] Confirm the best portfolio weights are non-negative and sum to one.
- [x] Confirm the same seed and configuration produce the same optimization
  result.
- [x] Decide which values are required in the final run result:
  expected return, risk, fitness, penalty, feasibility, and weights.

Useful checks:

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features
just dev-bound
just dev-single
```

Do not start frontier execution until this phase is understood and repeatable.

## Phase 2: Store one complete run

Goal: persist one execution and all data needed to inspect it later.

The migration already exists, with the full hierarchy:

```text
experiments
├── experiment_returns
└── runs
    ├── run_iterations
    └── run_particle_iterations
```

A run always belongs to an experiment, so `optimize-single-test` creates one
experiment with one run. The dataset and configuration are stored in the
experiment; the seed, target return, timing, and final results in the run.
Vectors (weights, positions, velocities) are `DOUBLE PRECISION[]` in the order
of `experiments.tickers`.

Implementation order:

1. [x] Define the migration and reversible down migration.
2. [x] Migration: replace `runs_unique_target_seed` with the partial unique
   index `runs_unique_active` (see "Run lifecycle" in
   `docs/PROJECT_CONTEXT.md`). Test: a failed run can be retried; a running or
   completed one cannot be duplicated.
3. [x] Migration: store the return matrix of each experiment, with its
   timestamps and asset order: table `experiment_returns`, one row per
   timestamp with a `DOUBLE PRECISION[]` in ticker order. Optional: a hash as
   an extra check.
4. Repository, committed before the optimization starts:
   - [x] Create an experiment. Save it and its return matrix in the same
     transaction; validate that each array has one value per asset and that the
     row count matches the dataset observations.
   - [ ] Create a run (`running`).
5. [ ] Repository: in one transaction, insert iteration and particle records in
   batches and mark the run `completed` with its final results.
6. [ ] Repository: on error, roll back and then mark the run `failed` in a
   separate statement, only if it is still `running`.
7. [ ] Connect `MemoryRecorder` output and `RunResult` to those functions in
   `optimize-single-test`. Apply `--seed` and `--target-return` to `Settings`
   before creating the experiment, so the stored configuration is the one used.

Edit the existing migration for steps 2 and 3 only while the database holds no
real results (see `docs/NOTES.md`); then run `just reset-db` and
`just dev-update`.

Acceptance check:

```text
one CLI execution
→ one run ID
→ one final run row
→ N iteration rows
→ N × swarm_size particle rows (only when [recording] particles = true;
  runs.particles_recorded says which)
→ the return matrix can be read back identical to the one used

one failure while inserting records
→ the run row still exists, with status failed and an error message
→ no iteration or particle rows for that run
→ the same (experiment, target, seed) can be run again
```

## Phase 3: Inspect and validate persisted data

Goal: prove that database data matches the in-memory run.

- [ ] Retrieve a run by ID.
- [ ] Compare its final result with the values printed by the CLI.
- [ ] Confirm iteration indexes start at zero and are consecutive.
- [ ] Confirm every iteration has the expected number of particle rows
      (zero when `particles_recorded` is false).
- [ ] Confirm the final global best is represented in the run result.
- [ ] Confirm a run can be inspected after restarting the program.
- [ ] Add focused tests for repository inserts and run completion.

At this point, the system should support reliable single-run analysis without
any frontier-specific tables or orchestration.

## Phase 4: Add experiment grouping

Goal: group related runs without changing the PSO algorithm.

The `experiments` table already exists and M2 creates one experiment per CLI
run. This phase puts many runs under the same experiment. One experiment is one
configuration (risk measure + velocity model) on one dataset.

Each run keeps its own seed and target return. Do not rely only on the current
configuration file, because it may change after the run is created.

The application-level experiment runner should:

1. Create an experiment.
2. Receive the common target grid.
3. Generate one or more seeds for each target.
4. Execute and persist each run.
5. On resume, mark interrupted runs as failed and retry failed ones, only with
   the same algorithm version, configuration, and data.
6. Leave frontier selection as a separate final step.

The `Pso` type should remain responsible only for one optimization. It should
not create experiment IDs or decide how multiple runs are selected.

## Phase 5: Run a target-return sweep

Goal: generate candidate solutions across the expected-return range.

Prerequisites: PSO parameters (B11), the real dataset (M5), and the exact
solution (M5b).

For the first frontier version:

- Use the **common grid** (see "Target grid" in `docs/PROJECT_CONTEXT.md`):
  the same targets for every configuration, passed to each experiment.
- Lower bound: the larger of the two minimum-risk returns (minimum variance and
  minimum CVaR), from the exact solution. Do **not** use the smallest asset
  mean: every target below the minimum-risk return gives the same portfolio.
- Upper bound: the largest asset mean (only reachable with 100 % in that
  asset, a useful stress test for the penalty λ).
- Generate a fixed number of equidistant target points between those bounds.
- Keep the two minimum-risk portfolios as separate reference points.
- Run one seed per point first.
- Persist every run under the same experiment.
- Review the results before adding multiple seeds.

After that works:

- Add a configurable number of seeds per target point.
- Record particles only for the first seed of each target (see "Recording
  policy" in `docs/PROJECT_CONTEXT.md`).
- Keep every run.
- Select the best feasible run for each target point, usually the lowest-risk
  result.

## Phase 6: Store derived frontier points

Goal: make the selected frontier easy to query without losing raw runs.

Add a derived `frontier_points` table containing:

- experiment ID
- target return
- selected run ID
- expected return
- risk
- fitness
- feasibility
- weights
- selection method

Frontier points should be recomputable from stored runs. Never use them as a
replacement for raw run data.

Start with a target-return sweep. Later, if needed, add Pareto-frontier
filtering across all feasible run results.

## Stop conditions

Pause and inspect the design if any of these become unclear:

- A run cannot be reproduced from its stored configuration and seed.
- The asset order is not known when reading stored weight vectors.
- The recorder snapshot timing no longer matches the meaning of its fields.
- A failed run can appear as completed.
- Frontier selection requires deleting or overwriting raw runs.

The priority is: **one correct persisted run first, then the real dataset and
the exact reference, then many runs, then frontier selection**.
