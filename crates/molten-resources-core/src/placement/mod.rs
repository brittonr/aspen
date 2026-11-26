//! Placement governance — resource requests, limits, quotas, priority, constraints, taints,
//! tolerations, and capacity evidence.
//!
//! Borrows scheduling ideas from Kubernetes but expresses them in canonical Preserves/capability
//! terms.

mod constraints;
mod fit;
mod model;

pub use constraints::evaluate_placement;
pub use fit::evaluate_placement_fit;
pub use fit::evaluate_taint_toleration_match;
pub use model::CapacityEvidence;
pub use model::ConstraintKind;
pub use model::ConstraintOperator;
pub use model::PlacementConstraint;
pub use model::PlacementDecision;
pub use model::PlacementRequest;
pub use model::ResourceAmounts;
pub use model::Taint;
pub use model::TaintEffect;
pub use model::Toleration;
pub use model::TolerationOperator;

pub const MAX_CONSTRAINTS: usize = 64;
pub const MAX_TAINT_TOLERATION_PAIRS: usize = 32;
const _: () = assert!(MAX_CONSTRAINTS > 0);
const _: () = assert!(MAX_TAINT_TOLERATION_PAIRS > 0);
