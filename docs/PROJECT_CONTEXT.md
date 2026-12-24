# Project context

Stable background for the project. For *what is happening now*, see
[`ROADMAP.md`](ROADMAP.md). For reference notes (migrations, tools), see
[`NOTES.md`](NOTES.md).

## Academic context

- Terminal project (proyecto terminal) for Ingeniería en Computación,
  UAM Cuajimalpa.
- No fixed deadline; periodic, informal reviews with the advisor.
- No mandated template or benchmarks. The process is flexible.
- Expected report: theoretical framework, methodology, results, and analysis.
  It is **not** meant to be a research paper.
- Guiding principle: neither the simplest possible version nor unnecessary
  complexity. Every addition should support a comparison in the report.

## Goal

Optimize cryptocurrency portfolios with Particle Swarm Optimization (PSO) and
**compare a small set of PSO configurations** on the same data.

The central question, in working form:

> How do the choice of risk measure and the choice of velocity model affect the
> quality, stability (across seeds), and convergence of PSO-optimized
> portfolios?

## Scope

In scope:

- Long-only, fully invested portfolios (`w_i ≥ 0`, `Σ w_i = 1`).
- Minimum risk subject to a target expected return, swept across the feasible
  range to trace an approximate efficient frontier.
- At least **2 risk measures (variance, CVaR) × 2 velocity models**, giving 4
  configurations.
- Multiple seeds per configuration and target, to measure variability.
- An exact solution (QP / LP) as the reference for PSO results.
- Recording raw run data (per iteration and per particle) for convergence and
  diversity analysis.

Undecided or optional:

- Swarm topology (global vs ring) as a third factor. It doubles the number of
  configurations (4 → 8); see the open decisions below.
- An equal-weight portfolio as an additional, naive reference.
- Out-of-sample evaluation (backtest).

Out of scope: short selling, leverage, transaction costs, cardinality limits,
rebalancing strategies, live trading.

## Methodology decisions

Changing any of these changes results. Record each change here and in
`CHANGELOG.md`.

| Topic | Current decision |
|---|---|
| Price data | Yahoo Finance via `yahoo_finance_api`, stored in `market_prices` |
| Alignment | Keep only timestamps present for every requested asset |
| Returns | **Simple** returns between consecutive prices (the legacy Python version used log returns) |
| Return timestamp | Each return carries the timestamp of its **final** price: row `i` goes from the previous common timestamp to `timestamps[i]`. The first price has no return |
| Expected return | Mean of `R · w` (per period) |
| Risk (implemented) | Population variance (ddof = 0) of portfolio returns |
| Fitness | `F(w; τ) = risk(w) + λ · max(0, τ − r̄(w))`, a one-sided penalty (only falling short of the target is penalized) |
| Feasibility | `shortfall ≤ eps` and finite fitness; defaults `λ = 50`, `eps = 1e-6` |
| Penalty λ | `λ = 50` for variance. The penalty is linear (exact): any λ above a finite threshold gives the constrained optimum, and that threshold is the frontier slope `d risk / d τ`, largest at the high-return end. Verification for each (risk measure, dataset): (1) λ ≥ 10 × the largest frontier slope, estimated by finite differences between consecutive sweep points (or taken from the multiplier of the exact solution, once it exists); (2) sensitivity check: a few targets with λ/10 and λ × 10 give the same solutions; (3) report the feasibility rate per target. Re-check when the risk measure changes (variance is in return², CVaR in return units) or the dataset changes. Evidence 2026-11-28 (AAPL/NVDA, Jan 2024): slope ≈ 0.033 near the top; λ ∈ {5, 50, 500} gave identical weights and all targets feasible, up to the 100 % NVDA corner. This evidence is limited: with two assets a binding target practically fixes the weights, so repeat it on the real dataset. |
| Constraint handling | Clip negative weights to 0, then normalize; uniform weights if all are 0 |
| Velocity after repair | Repair changes only the position; the velocity keeps the step the particle **intended** to take (classic "move, then repair"). Normalization alters almost every step (r₁ ⊙ (pbest − x) does not sum to 0), so in a 10-asset test the stored velocity differed from the actual displacement by ~25 %. Consequence for analysis: `velocity_norm_*` and stored velocities measure intended steps, not movement; use diversity metrics or differences of consecutive positions for actual movement. Alternatives considered: velocity = actual displacement, or projecting v to sum 0 before moving (both change results). |
| Initialization | **Uniform over the simplex** (Dirichlet(1): normalized Exp(1) draws); zero velocity. Every feasible portfolio is equally likely as a starting point. Changed 2026-11-28 from normalized U(0,1) draws, which bias the swarm toward equal weights (mean largest weight with 20 assets: 0.097 vs 0.180 for Dirichlet). In a 10-asset test (30 seeds) the old method was slightly better for diversified optima (mid targets) and Dirichlet better and ~20 % faster for concentrated optima (high targets); chosen mainly because it is unbiased. |
| Stopping | Fixed number of iterations (`StopReason::MaxIterations`) |
| Topology | Global best only. See "PSO parameters" for how this differs from Bratton & Kennedy (2007) |
| PSO parameters (decided 2026-12-24) | `ω = 0.72984`, `c1 = c2 = 1.49618`, 50 particles; the iteration budget is decided in M6. Sources and evidence: "PSO parameters" below |
| Dataset selection (decided 2026-12-22; dataset pending, M5) | The 10 largest cryptocurrencies by market cap **at the start of the period**, excluding stablecoins, wrapped tokens and staked tokens. The rule uses only information available at the start, to avoid selection bias (choosing coins because we know they did well). Wrapped and staked tokens nearly duplicate their underlying coin (e.g. WBTC and BTC). Pending: the period (at least two years), the source of the historical ranking, and coins that disappear or have gaps. Preferred option for the last one: exclude them and report it as a limitation, because dropping a coin for what happened **later** brings back part of the bias (survivorship); list the excluded coins in the report. |
| Second risk measure (decided 2026-12-22; planned, M4) | **CVaR** (expected loss in the worst 1 − α of periods). It looks at the tail, unlike variance, and also has an exact solution (LP). Pending: α. With α = 95 %, one year of daily data leaves only about 18 observations in the tail, hence at least two years. λ must be verified again because the units change. |
| Exact reference (decided 2026-12-22; planned, M5b) | Solve the same problems exactly (QP for variance, LP for CVaR) as a reference for PSO. It gives the distance to the true optimum (not only the variability across seeds), the exact lower bound of the target grid, and the multiplier of the return constraint, which is the threshold for λ. **Discuss with the advisor:** why use PSO if an exact solution exists? Justification: the project compares PSO configurations, and a problem with a known optimum is what allows measuring how good each one is; PSO is not claimed to beat the exact method here. PSO would also apply to variants that a QP or LP cannot handle directly (e.g. cardinality limits), which are out of scope. |
| Target grid (decided 2026-12-22; planned, M3) | **One common grid** for all configurations, so they can be compared target by target: N equidistant points, including both ends, from the **larger** of the two minimum-risk returns (minimum variance, minimum CVaR) to the largest asset mean. Below a measure's minimum-risk return the constraint does not bind and every target returns the same portfolio; starting at the larger one makes targets above it bind for both measures. The two minimum-risk portfolios are kept as separate reference points. The bounds come from the exact solution, computed once per dataset and passed to every experiment. This replaces the 2026-11-28 plan (one PSO run per experiment and per risk measure), which would give each configuration a slightly different grid. |
| Cross-evaluation (decided 2026-12-22; planned, M7) | Every final portfolio is evaluated with **both** risk measures, whichever one it was optimized for. Fitness values of different measures have different units and cannot be compared directly. Computed afterwards from the final weights and the stored return matrix. |
| Units | Everything the optimizer uses is **per period** (daily for daily data): returns, expected return, risk, `target_return`, shortfall. Nothing is annualized inside the optimizer. |
| Annualization (presentation only) | **Arithmetic** convention with P = `periods_per_year` (365 for crypto, ~252 for stocks): return × P, variance × P, volatility × √P. The compound form (1 + r̄)^P − 1 is not used (it overstates growth for volatile returns and distorts the frontier). Implemented in `domain::annualization`; used by the CLI; Quarto and Metabase must use the same formulas. |

Known open issues in the formulation:

- How to handle non-finite fitness during global-best selection
  (TODOs in `pso.rs` and `particle.rs`).

### PSO parameters

Decided 2026-12-24 (review item 11). They replace `ω = 0.8, c1 = 0.5, c2 = 0.9`,
which had no source. They are adopted **because of their source**, not because
they won a comparison.

| Parameter | Value | Source |
|---|---|---|
| ω | 0.72984 | Clerc & Kennedy (2002): χ for φ₁ = φ₂ = 2.05 |
| c1 = c2 | 1.49618 | Same: 2.05 · χ |
| Swarm size | 50 | Bratton & Kennedy (2007), **cited only for this** |
| Iterations | pending (M6) | Convergence curves on the real dataset (review item 13b) |

A test derives ω, c1 and c2 from the formula. Five decimals are kept because
2.05 × 0.7298 is 1.49609, not 1.49618.

**Stability.** Poli (2009): with |ω| < 1 and **c1 = c2**, particles are stable if
c1 + c2 < 24(1 − ω²)/(7 − 5ω). Here 2.99 < 3.35. The condition does not consider
our repair step, so it is a guide, not a proof.

**Difference from Bratton & Kennedy.** Their standard PSO uses a **ring**
topology; ours uses the **global best**. A ring spreads information slowly to
avoid getting trapped in local optima. Our problems have no local optima other
than the global one: portfolio variance and CVaR are convex in the weights, the
penalty `λ · max(0, τ − r̄(w))` is convex too, and so is the set of long-only,
fully invested portfolios. The faster topology is therefore a reasonable choice.
Convexity does not guarantee that a swarm converges, though: it can still stop
early, which is why results are compared with the exact solution (M5b) and the
iteration budget is checked (M6).

**Check against the previous values.** Same synthetic returns (10 assets, 730
days), 30 seeds, targets, 50 particles and 100 iterations for both. The gap is
relative to the best solution known, from longer runs of both configurations.

| Target | Parameters | Feasible | Mean gap | Largest gap | Fitness std | Last improvement (mean iteration) |
|---|---|---|---|---|---|---|
| Loose (does not bind) | previous | 30/30 | 0.12 % | 2.62 % | 1.6e-6 | 96.0 |
| | new | 30/30 | 0.11 % | 2.62 % | 1.6e-6 | 97.0 |
| Middle | previous | 30/30 | 0.95 % | 10.62 % | 1.3e-5 | 95.4 |
| | new | 30/30 | 0.46 % | 2.32 % | 3.9e-6 | 93.0 |
| Near the maximum | previous | 30/30 | 0.43 % | 5.64 % | 2.7e-5 | 91.0 |
| | new | 30/30 | 0.27 % | 0.78 % | 6.8e-6 | 89.1 |

The new values do not fail, and vary less across seeds at the two binding
targets. This is one synthetic dataset, so it supports nothing more general. Both
configurations still improve near iteration 90 or later, which confirms that 100
iterations must be reviewed in M6. Reproduce it with
`cargo run --release --example compare_inertia_parameters`.

**Candidate for M4: decreasing inertia**, linearly from 0.9 to 0.4 (Shi &
Eberhart, 1999). They used **c1 = c2 = 2.0**. Using 1.49618 instead is **our
adaptation**, so that inertia is the only difference from the baseline and its
effect can be isolated; the report must not present it as their configuration.
With c1 + c2 = 2.99, Poli's condition holds only for ω below about 0.785, so
roughly the first 23 % of the run would be outside the stable region.

## Architecture

```text
Yahoo Finance ──update-db──▶ PostgreSQL: market_prices
                                   │
                         dataset::build (align + returns)
                                   ▼
                       Dataset { assets, timestamps, returns }
                                   │
          Pso::new(fitness, velocity, …, seeded StdRng)
                                   │  optimization(&mut RunRecorder)
                                   ▼
             RunResult + per-iteration / per-particle records
                                   │
              PostgreSQL: experiments → experiment_returns
                                   │  → runs → run_iterations → run_particle_iterations
                                   ▼
            Metabase (quick exploration)   Quarto (dashboard + report)
```

The strategy traits (`FitnessFunction`, `RiskMeasure`, `VelocityModel`) are the
extension points for new variants. Each one also exposes `name()` and
`params()`, so the configuration of every run can be stored.

## Data model (PostgreSQL)

- `market_prices(symbol, timestamp, open, high, low, close, adjclose, volume)`.
- `experiments`: an immutable snapshot of tickers (in weight order), date range,
  dataset statistics, effective config (JSONB), and `algorithm_version`.
  `dataset_start` and `dataset_end` are the first and last timestamps of the
  return matrix; the requested range is in `config`.
- `experiment_returns`: the return matrix the experiment used, one row per
  (experiment, timestamp), with the returns as an array in the order of
  `experiments.tickers`. `timestamp` is Unix seconds, as in `market_prices`.
  Empty, `NULL`, and non-finite returns are rejected. The schema cannot check
  the array length or the number of rows; `experiments::create_experiment` does,
  and writes the experiment and its matrix in one transaction. A hash may be
  added as an extra check.
- `runs`: at most one running or completed run per (experiment, target return,
  seed), enforced by the partial unique index `runs_unique_active`; failed runs
  are kept and do not block a retry. Status `running|completed|failed`; final result;
  `particles_recorded` says whether particle rows were stored.
- `run_iterations`: global-best and swarm statistics per iteration.
- `run_particle_iterations`: the state of each particle per iteration.
  Only for some runs (see "Recording policy" below).
- View `run_particle_weights`: weights expanded with ticker names.

### Run lifecycle

Decided 2026-12-22. Implemented in `src/experiments/` (`create_experiment`,
`create_run`, `finish_run`); `optimize-single-test` uses it through `run_single`.
A rollback must never erase the record of a failed run.

1. Insert the experiment with its return matrix (in the same transaction) and
   the run (`running`), and **commit before optimizing**.
2. Run the PSO with no open transaction.
3. In **one** transaction: insert iterations and particles, and update the run
   to `completed` with its final results.
4. On any error: roll back, then mark the run `failed` with its
   `error_message` in a **separate** statement, only if it is still `running`.

If the process is killed or the database goes down, the run stays `running`.
When a sweep resumes, such runs are marked `failed` (`interrupted`); this is
only safe with one runner per experiment.

**`completed` and `failed` describe the execution, not the portfolio.** A run
that ends without reaching the target return is `completed` with
`final_feasible = false`: it is a valid result and counts in the feasibility
rate. `failed` is only for execution, validation, and database errors.

**Retries.** A partial unique index ignores failed runs:

```sql
CREATE UNIQUE INDEX runs_unique_active
    ON runs (experiment_id, target_return, seed)
    WHERE status <> 'failed';
```

A retry is a new row, so every failed attempt is kept, while running and
completed runs still cannot be duplicated. A retry must use the same algorithm
version, configuration, and data; otherwise it is a new experiment. Analysis
queries must filter by `status = 'completed'`.

**Reproducing a run.** The database is enough: the return matrix
(`experiment_returns`), `experiments.config`, and the `target_return` and `seed`
of the run give the same weights and fitness bit by bit, with the same
`algorithm_version` (tested in `tests/single_run.rs`). `update-db` may overwrite
prices without affecting stored experiments.

### NULL and non-finite values

PostgreSQL would accept `NaN` and infinity in any `DOUBLE PRECISION` column, but
no result column ever stores them. What the code does instead depends on the
column:

| Columns | `NULL` means |
|---|---|
| `run_iterations`: `gbest_fitness`, `gbest_return`, `gbest_risk`, `gbest_shortfall`, `gbest_penalty` | The global best had no finite value yet |
| `run_iterations`: `fitness_*`, `pbest_fitness_mean` | No particle had a finite value to summarize (`non_finite_count` says how many did not) |
| `run_particle_iterations`: `fitness`, `expected_return`, `risk`, `penalty`, `shortfall` | That evaluation was not finite |
| `run_particle_iterations`: `pbest_fitness` | The particle has not found a finite solution yet |
| `runs`: `final_*`, `duration_us`, `stop_reason` | The run is not `completed`. Never "not finite" |
| `runs`: `finished_at` | The run is still `running` |
| `runs`: `error_message` | The run is not `failed` |
| `experiments`: `description` | No description was given |

Every other column is `NOT NULL`. A non-finite value in the final result
(fitness, return, risk, penalty, shortfall, or any weight), or in a recorded
column that is `NOT NULL` (positions, velocities, diversity, velocity norms), is
a typed error (`InvalidRun`) and the run is marked `failed`.

SQL aggregates such as `AVG` skip `NULL`, so check `non_finite_count` before
averaging these statistics.

### Recording policy

- `run_iterations` (global best, fitness distribution, diversity, velocity) is
  stored for **every** run. It is what the statistical comparisons use.
- `run_particle_iterations` is large: `iterations × swarm_size` rows per run
  (about 12 million rows, several GB, for 2 400 runs of 100 × 50). It is only
  illustrative (swarm animations, trajectories), so experiments store it only
  for a few representative runs: the first seed of each (configuration,
  target). Controlled by `[recording] particles` in the config.
- Insert rows in batches (sqlx `QueryBuilder::push_values`, ~1 000 rows per
  statement) inside one transaction per run (step 3 of the run lifecycle; the
  `runs` row itself is committed earlier). `UNNEST` does not work here:
  Postgres flattens arrays of arrays, and positions are arrays.

## Tooling

- **Rust** (edition 2024): optimizer and data pipeline. The CLI is `pso-crypto`.
- **PostgreSQL 17** (docker compose): market data, experiments, results.
- **Metabase** (docker compose, port 3000): quick, ad-hoc exploration of the database.
- **Quarto** (planned): an analysis dashboard and the final report, with figures
  generated directly from the database. The language for analysis cells
  (Python or R) is still undecided.
- **Glossary** (planned): Quarto pages in `docs/glossary/`, **in Spanish**, one
  per concept (PSO, statistics, risk measures), each with a simple explanation,
  the formula, and how it relates to the code. It feeds the final report.
- **Nix flake + direnv**: dev shell. **just**: command shortcuts.

## History

The first version was written in Python and Streamlit (`origin/main`). It had
5 risk measures (CVaR, VaR, variance, semivariance, max drawdown), Inertia and
Constriction velocity models, Ring and Global topologies, convergence-based
stopping, and a backtest. The Rust rewrite on `revamp` replaces it entirely and
deliberately starts fresh instead of porting it.
