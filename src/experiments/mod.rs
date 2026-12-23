//! Experiments: the layer above [`Pso`](crate::optimizer::pso::Pso) that stores
//! what each optimization used and produced.

mod repository;
mod runs;

pub use repository::{InvalidExperiment, ROWS_PER_INSERT, create_experiment};
pub use runs::{InvalidRun, NewRun, complete_run, create_run, fail_run, finish_run};
