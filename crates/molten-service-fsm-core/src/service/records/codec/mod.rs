//! Canonical encoding and reading of the service records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod decode;
mod encode;
mod receipts;
mod shape;

pub use decode::parse_unit_demand;
pub use decode::parse_unit_link;
pub use decode::parse_unit_manifest;
pub use decode::parse_unit_monitor;
pub use decode::parse_unit_status;
pub use decode::parse_unit_supervisor;
pub use encode::unit_cleanup_receipt_value;
pub use encode::unit_demand_value;
pub use encode::unit_lifecycle_receipt_value;
pub use encode::unit_link_value;
pub use encode::unit_manifest_value;
pub use encode::unit_monitor_value;
pub use encode::unit_restart_decision_value;
pub use encode::unit_restart_policy_value;
pub use encode::unit_status_value;
pub use encode::unit_supervisor_value;
pub use receipts::parse_unit_cleanup_receipt;
pub use receipts::parse_unit_lifecycle_receipt;
pub use receipts::parse_unit_record;
pub use receipts::parse_unit_restart_decision;
pub use receipts::parse_unit_restart_policy;
