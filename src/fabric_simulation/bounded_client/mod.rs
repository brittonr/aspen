//! Versioned client boundary for the existing bounded native Raft scenario and its single-vCPU
//! ChaosControl guest profile. This is not a ChaosControl executor or a guest qualification
//! receipt.
#[path = "protocol/codec.rs"]
mod codec;
mod controls;
#[path = "protocol/input.rs"]
mod model;
mod oracle;

pub use codec::*;
pub use controls::*;
pub use model::*;
pub use oracle::*;

#[cfg(test)]
mod tests;
