//! Experiments: the layer above [`Pso`](crate::optimizer::pso::Pso) that stores
//! what each optimization used and produced.

mod repository;

pub use repository::{InvalidExperiment, RETURN_ROWS_PER_INSERT, create_experiment};
