//! Contract of one Molten node per single-vCPU ChaosControl guest: explicit cohort input, launch
//! selection and the line-framed observation records the guest emits. These types identify and
//! bound data; they do not attest that a guest executed, nor qualify a campaign.

mod input;
mod launch;
mod record;

pub use input::*;
pub use launch::*;
pub use record::*;

#[cfg(test)]
pub(crate) mod tests;
