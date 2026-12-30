//! Job DAGs (`molten::workload`): the `molten` shell over the `no_std`
//! `molten-job-dag-core` kernel.

#[path = "dag/mod.rs"]
mod tree;

pub use self::tree::*;
