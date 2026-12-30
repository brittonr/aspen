//! Fail-closed Rising-Tide world promotion gate.

#[path = "slots.rs"]
mod bins;
#[cfg(test)]
mod boundtests;
mod gate;

pub use gate::PromotionDecision;
pub use gate::PromotionEvalInput;
pub use gate::RisingTidePromotionVerdict;
pub use gate::evaluate_world_promotion;
pub use gate::evaluate_world_promotion_with_trusted_keys;
