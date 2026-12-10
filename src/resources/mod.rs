//! Resource governance (`molten::supplies`, alias `molten::supplies`).
//!
//! The pure kernels live in the `no_std` crate `molten-resources-core`: grants, backpressure, and
//! receipts; runtime limit admission; declarative records and deletion gates; the admission
//! chain; watch informers; placement; and reconcile controllers. This module re-exports them and
//! binds every fallible kernel function to the root `crate::failures::Result`, converting a kernel
//! refusal with `Failure::from_kernel`. The one fallible method on a re-exported kernel type,
//! `ResourceIdentity::validate`, returns the kernel's `ResourceError`; shell code uses
//! `validate_resource_identity` for the `Failure` form.

mod laws;
#[cfg(test)]
mod parity;
mod values;

pub use laws::coalesce_work_queue_item;
pub use laws::evaluate_deletion_gate;
pub use laws::evaluate_placement_fit;
pub use laws::evaluate_reconcile;
pub use laws::evaluate_taint_toleration_match;
pub use laws::schedule_retry;
pub use laws::validate_cursor_freshness;
pub use laws::validate_metadata;
pub use laws::validate_resource_identity;
pub use laws::validate_resource_record;
pub use laws::validate_scoped_name;
pub use laws::validate_selector_authority;
pub use laws::validate_status_condition;
pub use laws::validate_watch_events;
pub use molten_resources_core::budgets::*;
pub use molten_resources_core::controllers::*;
pub use molten_resources_core::grants::*;
pub use molten_resources_core::informers::*;
pub use molten_resources_core::intake::*;
pub use molten_resources_core::records::*;
pub use molten_resources_core::scheduling::*;
pub use values::adapter_budget_decision;
pub use values::admit_runtime_limits;
pub use values::apply_mailbox_backpressure;
pub use values::consume_resource;
pub use values::deterministic_schedule;
pub use values::enforce_assertion_bound;
pub use values::parse_consumption;
pub use values::parse_resource_grant;
pub use values::plan_job_stages;
pub use values::resource_grant_value;
