//! Job DAGs (`molten::workload`): the `molten` shell over the `no_std`
//! `molten-job-dag-core` kernel.

#[path = "dag/mod.rs"]
mod tree;

#[cfg(test)]
use self::tree::convert;
#[cfg(test)]
use self::tree::ingest;
#[cfg(test)]
use self::tree::ports;
pub use self::tree::*;
