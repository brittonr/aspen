#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod binding;
mod model;
mod operation;

pub use binding::classify_generation;
pub use binding::diagnose_retirement;
pub use binding::diagnose_transition;
pub use binding::plan_molten_cutover;
pub use binding::resolve_system_extension_callback;
pub use binding::resolve_unit_once;
pub use binding::retirement_is_complete;
pub use binding::validate_source_pins;
pub use model::*;
pub use operation::admit_directional_compatibility;
pub use operation::derive_semantic_subject_identity;
pub use operation::diagnose_semantic_mismatch;
pub use operation::validate_exact_handler;
pub use operation::validate_semantic_surfaces;

#[cfg(test)]
mod tests;
