//! Canonical encoding and reading of the service records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod decode;
mod encode;
mod receipts;
mod shape;

pub use decode::parse_service_demand;
pub use decode::parse_service_link;
pub use decode::parse_service_manifest;
pub use decode::parse_service_monitor;
pub use decode::parse_service_status;
pub use decode::parse_service_supervisor;
pub use encode::service_cleanup_receipt_value;
pub use encode::service_demand_value;
pub use encode::service_lifecycle_receipt_value;
pub use encode::service_link_value;
pub use encode::service_manifest_value;
pub use encode::service_monitor_value;
pub use encode::service_restart_decision_value;
pub use encode::service_restart_policy_value;
pub use encode::service_status_value;
pub use encode::service_supervisor_value;
pub use receipts::parse_service_cleanup_receipt;
pub use receipts::parse_service_lifecycle_receipt;
pub use receipts::parse_service_record;
pub use receipts::parse_service_restart_decision;
pub use receipts::parse_service_restart_policy;
