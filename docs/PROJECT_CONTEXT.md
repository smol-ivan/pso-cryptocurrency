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
- At least **2 risk measures × 2 velocity models**, giving 4 configurations.
- Multiple seeds per configuration and target, to measure variability.
- Recording raw run data (per iteration and per particle) for convergence and
  diversity analysis.

Undecided or optional:

- Swarm topology (global vs ring) as a third factor. It doubles the number of
  configurations (4 → 8); see the open decisions below.
- A non-PSO reference, such as an equal-weight portfolio or an analytic
  minimum-variance solution, used to check results.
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
| Expected return | Mean of `R · w` (per period) |
| Risk (implemented) | Population variance (ddof = 0) of portfolio returns |
| Fitness | `F(w; τ) = risk(w) + λ · max(0, τ − r̄(w))`, a one-sided penalty (only falling short of the target is penalized) |
| Feasibility | `shortfall ≤ eps` and finite fitness; defaults `λ = 50`, `eps = 1e-6` |
| Penalty λ | `λ = 50` for variance. The penalty is linear (exact): any λ above a finite threshold gives the constrained optimum, and that threshold is the frontier slope `d risk / d τ`, largest at the high-return end. Verification for each (risk measure, dataset): (1) λ ≥ 10 × the largest frontier slope, estimated by finite differences between consecutive sweep points; (2) sensitivity check: a few targets with λ/10 and λ × 10 give the same solutions; (3) report the feasibility rate per target. Re-check when the risk measure changes (variance is in return², CVaR in return units) or the dataset changes. Evidence 2026-11-28 (AAPL/NVDA, Jan 2024): slope ≈ 0.033 near the top; λ ∈ {5, 50, 500} gave identical weights and all targets feasible, up to the 100 % NVDA corner. |
| Constraint handling | Clip negative weights to 0, then normalize; uniform weights if all are 0 |
| Velocity after repair | Repair changes only the position; the velocity keeps the step the particle **intended** to take (classic "move, then repair"). Normalization alters almost every step (r₁ ⊙ (pbest − x) does not sum to 0), so in a 10-asset test the stored velocity differed from the actual displacement by ~25 %. Consequence for analysis: `velocity_norm_*` and stored velocities measure intended steps, not movement; use diversity metrics or differences of consecutive positions for actual movement. Alternatives considered: velocity = actual displacement, or projecting v to sum 0 before moving (both change results). |
| Initialization | **Uniform over the simplex** (Dirichlet(1): normalized Exp(1) draws); zero velocity. Every feasible portfolio is equally likely as a starting point. Changed 2026-11-28 from normalized U(0,1) draws, which bias the swarm toward equal weights (mean largest weight with 20 assets: 0.097 vs 0.180 for Dirichlet). In a 10-asset test (30 seeds) the old method was slightly better for diversified optima (mid targets) and Dirichlet better and ~20 % faster for concentrated optima (high targets); chosen mainly because it is unbiased. |
| Stopping | Fixed number of iterations (`StopReason::MaxIterations`) |
| Topology | Global best only |
| Target sweep (planned, M3) | From the minimum-risk portfolio's return to the largest asset mean, N equidistant points including both ends. The lower bound is **not** the smallest asset mean: below the return of the global minimum-variance portfolio (GMV), the constraint does not bind and every target returns the GMV. The lower bound comes from one PSO run with a non-binding target (penalty inactive), computed **once per experiment** (first seed) so every seed shares the same target grid; that run is the first frontier point. With another risk measure (M4), the minimum-risk portfolio changes, so the lower bound is computed per risk measure. |
| Units | Everything the optimizer uses is **per period** (daily for daily data): returns, expected return, risk, `target_return`, shortfall. Nothing is annualized inside the optimizer. |
| Annualization (presentation only) | **Arithmetic** convention with P = `periods_per_year` (365 for crypto, ~252 for stocks): return × P, variance × P, volatility × √P. The compound form (1 + r̄)^P − 1 is not used (it overstates growth for volatile returns and distorts the frontier). Implemented in `domain::annualization`; used by the CLI; Quarto and Metabase must use the same formulas. |

Known open issues in the formulation:

- How to handle non-finite fitness during global-best selection
  (TODOs in `pso.rs` and `particle.rs`).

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
                      (planned) PostgreSQL: experiments → runs
                                   │       → run_iterations → run_particle_iterations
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
- `runs`: one per (experiment, target return, seed), enforced by a unique
  constraint; status `running|completed|failed`; final result;
  `particles_recorded` says whether particle rows were stored.
- `run_iterations`: global-best and swarm statistics per iteration.
- `run_particle_iterations`: the state of each particle per iteration.
  Only for some runs (see "Recording policy" below).
- View `run_particle_weights`: weights expanded with ticker names.

### Recording policy

- `run_iterations` (global best, fitness distribution, diversity, velocity) is
  stored for **every** run. It is what the statistical comparisons use.
- `run_particle_iterations` is large: `iterations × swarm_size` rows per run
  (about 12 million rows, several GB, for 2 400 runs of 100 × 50). It is only
  illustrative (swarm animations, trajectories), so experiments store it only
  for a few representative runs: the first seed of each (configuration,
  target). Controlled by `[recording] particles` in the config.
- Insert rows in batches (sqlx `QueryBuilder::push_values`, ~1 000 rows per
  statement) inside one transaction per run. `UNNEST` does not work here:
  Postgres flattens arrays of arrays, and positions are arrays.

## Tooling

- **Rust** (edition 2024): optimizer and data pipeline. The CLI is `pso-crypto`.
- **PostgreSQL 17** (docker compose): market data, experiments, results.
- **Metabase** (docker compose, port 3000): quick, ad-hoc exploration of the database.
- **Quarto** (planned): an analysis dashboard and the final report, with figures
  generated directly from the database. The language for analysis cells
  (Python or R) is still undecided.
- **Nix flake + direnv**: dev shell. **just**: command shortcuts.

## History

The first version was written in Python and Streamlit (`origin/main`). It had
5 risk measures (CVaR, VaR, variance, semivariance, max drawdown), Inertia and
Constriction velocity models, Ring and Global topologies, convergence-based
stopping, and a backtest. The Rust rewrite on `revamp` replaces it entirely and
deliberately starts fresh instead of porting it.
