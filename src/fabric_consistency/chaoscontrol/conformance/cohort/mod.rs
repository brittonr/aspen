//! Contract of one Molten node per single-vCPU ChaosControl guest: explicit cohort input, launch
//! selection and the line-framed observation records the guest emits. These types identify and
//! bound data; they do not attest that a guest executed, nor qualify a campaign.

mod framing;
mod membership;
mod startup;

pub use framing::*;
pub use membership::*;
pub use startup::*;

#[cfg(test)]
pub(crate) mod tests;
