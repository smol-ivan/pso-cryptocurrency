use super::particle::Particle;
use crate::domain::types::Weights;
use ndarray_rand::RandomExt;
use serde::{Deserialize, Serialize};

use ndarray::Array1;

use ndarray_rand::rand;
use ndarray_rand::rand_distr::Uniform;

/// Defines the interface for particle velocity update strategies.
///
/// Implementations determine how particle velocities and positions
/// evolve during the PSO optimization process. They also provide
/// a mechanism to repair positions according to the search-space
/// constraints.
pub trait VelocityModel: Send + Sync {
    /// Updates a particle's velocity and position.
    ///
    /// # Arguments
    ///
    /// * `particle` - Particle whose velocity and position will be updated.
    /// * `best_global` - Particle representing the best global solution found.
    /// * `dimension` - Number of dimensions in the search space.
    /// * `rng` - Random number generator initialized with the optimizer seed.
    fn update(
        &self,
        particle: &mut Particle,
        best_global: &Particle,
        dimension: usize,
        rng: &mut rand::rngs::StdRng,
    );

    /// Repairs a particle position to satisfy the search-space constraints.
    ///
    /// # Arguments
    ///
    /// * `position` - Mutable particle position to repair.
    fn repair_position(&self, position: &mut Weights);

    fn name(&self) -> &'static str;
    fn params(&self) -> serde_json::Value;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct InertiaParams {
    /// Cognitive acceleration coefficient.
    pub c1: f64,

    /// Social acceleration coefficient.
    pub c2: f64,

    /// Inertia weight controlling the influence of the previous velocity.
    pub inertia: f64,
}

impl Default for InertiaParams {
    /// Constriction coefficients of Clerc & Kennedy (2002) for
    /// $\varphi_1 = \varphi_2 = 2.05$, written as an inertia model and rounded
    /// to five decimals (project decision, 2026-12-24):
    ///
    /// $$\omega = \chi = \frac{2}{\left|2 - \varphi - \sqrt{\varphi^2 - 4\varphi}\right|},
    /// \qquad c_1 = c_2 = 2.05\,\chi, \qquad \varphi = \varphi_1 + \varphi_2$$
    fn default() -> Self {
        Self {
            c1: 1.49618,
            c2: 1.49618,
            inertia: 0.72984,
        }
    }
}

/// Particle velocity update strategy based on the inertia weight model.
///
/// The model combines the particle's previous velocity, its personal
/// best position, and the global best position to determine its
/// next movement.
pub struct InertiaM {
    params: InertiaParams,
}

impl InertiaM {
    pub fn new(params: InertiaParams) -> Self {
        InertiaM { params }
    }
}

impl VelocityModel for InertiaM {
    /// Updates a particle's velocity and position using the inertia-based model.
    ///
    /// With $r_1, r_2 \sim U(0,1)^n$ drawn per dimension and $\odot$ the
    /// element-wise product:
    ///
    /// $$v \leftarrow \omega\, v + c_1\, r_1 \odot (p_{best} - x) + c_2\, r_2 \odot (g_{best} - x)$$
    ///
    /// $$x \leftarrow \operatorname{repair}(x + v)$$
    ///
    /// where $p_{best}$ is the particle's best position and $g_{best}$ is the
    /// global best's best position.
    ///
    /// # Velocity after repair
    ///
    /// The stored velocity is the step the particle **intended** to take, $v$,
    /// not the actual displacement $\operatorname{repair}(x + v) - x$: repair
    /// does not modify the velocity (project decision, 2026-11-28).
    ///
    /// Normalization changes almost every step, because
    /// $r_1 \odot (p_{best} - x)$ no longer sums to zero. In a 10-asset test,
    /// the stored velocity differed from the actual displacement by about 25 %.
    /// Velocity norms therefore measure intended steps; use differences of
    /// consecutive positions to measure actual movement.
    ///
    /// # Arguments
    ///
    /// * `particle` - Particle to update.
    /// * `best_global` - Global best particle used by the social component.
    /// * `dimension` - Number of dimensions used to generate the random vectors.
    /// * `rng` - Random number generator initialized with the optimizer seed.
    fn update(
        &self,
        particle: &mut Particle,
        best_global: &Particle,
        dimension: usize,
        rng: &mut rand::rngs::StdRng,
    ) {
        // Generate random acceleration vectors for the cognitive and social components.
        let r1 = Array1::<f64>::random_using(dimension, Uniform::new(0.0, 1.0).unwrap(), rng);
        let r2 = Array1::<f64>::random_using(dimension, Uniform::new(0.0, 1.0).unwrap(), rng);

        let inertia_cmp = self.params.inertia * &particle.velocity;
        let personal_cmp = self.params.c1 * &r1 * (&particle.best_position - &particle.position);
        let social_cmp = self.params.c2 * &r2 * (&best_global.best_position - &particle.position);

        particle.velocity = inertia_cmp + personal_cmp + social_cmp;
        particle.position += &particle.velocity;

        // Only the position is repaired; the velocity keeps the intended step.
        self.repair_position(&mut particle.position);
    }

    /// Repairs a particle position to satisfy portfolio weight constraints.
    ///
    /// Negative weights are clipped to zero, and the remaining values
    /// are normalized so that their sum equals one.
    ///
    /// If all weights are zero after clipping, a uniform allocation
    /// is assigned across all dimensions.
    ///
    /// The particle's velocity is **not** changed (see [`InertiaM::update`]).
    ///
    /// # Arguments
    ///
    /// * `position` - Mutable vector of portfolio weights to repair.
    fn repair_position(&self, position: &mut Weights) {
        // Clip negative weights to enforce non-negative allocations.
        position.mapv_inplace(|x| x.max(0.0));

        let sum = position.sum();

        // We do not like division by zero
        // Edge case consideration
        // TODO: Validate non-finite position values before normalization.
        if sum > 0.0 {
            // Normalize weights to ensure their sum equals one.
            *position /= sum;
        } else {
            // Assign a uniform allocation when all weights are zero.
            let n = position.len() as f64;
            position.fill(1. / n);
        }
    }

    fn name(&self) -> &'static str {
        "inertia"
    }

    fn params(&self) -> serde_json::Value {
        serde_json::to_value(&self.params).expect("params serialize")
    }
}
