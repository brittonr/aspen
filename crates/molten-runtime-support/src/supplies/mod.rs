//! Resource governance (`molten::supplies`, alias `molten::supplies`).
//!
//! The pure kernels live in the `no_std` crate `molten-resources-core`: grants, backpressure, and
//! receipts; runtime limit admission; declarative records and deletion gates; the admission
//! chain; watch informers; placement; and reconcile controllers. This module re-exports them and
//! binds every fallible kernel function to `molten_node_host::error::Result`, converting a kernel
//! refusal with `Failure::from_kernel`. The one fallible method on a re-exported kernel type,
//! `ResourceIdentity::validate`, returns the kernel's `ResourceError`; shell code uses
//! `validate_resource_identity` for the `Failure` form.

mod laws;
#[cfg(test)]
mod parity;
mod values;

mod record_surface {
    pub use molten_resources_core::records::*;

    pub use super::laws::evaluate_deletion_gate;
    pub use super::laws::validate_metadata;
    pub use super::laws::validate_resource_identity;
    pub use super::laws::validate_resource_record;
    pub use super::laws::validate_scoped_name;
    pub use super::laws::validate_status_condition;
}

mod runtime_surface {
    pub use molten_resources_core::controllers::*;
    pub use molten_resources_core::informers::*;
    pub use molten_resources_core::intake::*;
    pub use molten_resources_core::scheduling::*;

    pub use super::laws::coalesce_work_queue_item;
    pub use super::laws::evaluate_placement_fit;
    pub use super::laws::evaluate_reconcile;
    pub use super::laws::evaluate_taint_toleration_match;
    pub use super::laws::schedule_retry;
    pub use super::laws::validate_cursor_freshness;
    pub use super::laws::validate_selector_authority;
    pub use super::laws::validate_watch_events;
}

mod grant_surface {
    pub use molten_resources_core::budgets::*;
    pub use molten_resources_core::grants::*;

    pub use super::values::adapter_budget_decision;
    pub use super::values::admit_limit_profile;
    pub use super::values::apply_mailbox_backpressure;
    pub use super::values::consume_resource;
    pub use super::values::deterministic_schedule;
    pub use super::values::enforce_assertion_bound;
    pub use super::values::parse_consumption;
    pub use super::values::parse_resource_grant;
    pub use super::values::plan_job_stages;
    pub use super::values::resource_grant_value;
}

pub use self::grant_surface::*;
pub use self::record_surface::*;
pub use self::runtime_surface::*;
