//! Fail-closed Rising-Tide world promotion gate.

#[path = "promotion/slots.rs"]
mod bins;
#[path = "promotion/gate.rs"]
mod gate;

pub use gate::PromotionDecision;
pub use gate::PromotionEvalInput;
pub use gate::RisingTidePromotionVerdict;
pub use gate::evaluate_world_promotion;
pub use gate::evaluate_world_promotion_with_trusted_keys;
