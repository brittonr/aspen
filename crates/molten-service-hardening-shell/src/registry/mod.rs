//! Shell facade over the kernel's canonical service records.
//!
//! The record types, builders and readers live in `molten_service_fsm_core::roster` on
//! `PackedValue`. This module keeps the `IOValue` signatures callers use, converting at the
//! boundary, and keeps the one rule that reads rendered text: `service_summary` scans a record's
//! text form for sensitive markers before the kernel renders the summary.

pub use molten_service_fsm_core::roster::ServiceCleanupReceipt;
pub use molten_service_fsm_core::roster::ServiceCleanupReceiptInput;
pub use molten_service_fsm_core::roster::ServiceDemand;
pub use molten_service_fsm_core::roster::ServiceDemandInput;
pub use molten_service_fsm_core::roster::ServiceLifecycleReceipt;
pub use molten_service_fsm_core::roster::ServiceLifecycleReceiptInput;
pub use molten_service_fsm_core::roster::ServiceLink;
pub use molten_service_fsm_core::roster::ServiceLinkInput;
pub use molten_service_fsm_core::roster::ServiceManifest;
pub use molten_service_fsm_core::roster::ServiceManifestInput;
pub use molten_service_fsm_core::roster::ServiceMonitor;
pub use molten_service_fsm_core::roster::ServiceMonitorInput;
pub use molten_service_fsm_core::roster::ServiceRecord;
pub use molten_service_fsm_core::roster::ServiceRestartDecision;
pub use molten_service_fsm_core::roster::ServiceRestartDecisionInput;
pub use molten_service_fsm_core::roster::ServiceRestartPolicy;
pub use molten_service_fsm_core::roster::ServiceRestartPolicyInput;
pub use molten_service_fsm_core::roster::ServiceStatus;
pub use molten_service_fsm_core::roster::ServiceStatusInput;
pub use molten_service_fsm_core::roster::ServiceSupervisor;
pub use molten_service_fsm_core::roster::ServiceSupervisorInput;

type IoValue = preserves::IOValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

#[cfg(test)]
mod tests;

/// Converts a service record kernel denial into the shell failure it always was, keeping its class
/// and message.
pub fn records_failure(error: molten_service_fsm_core::denial::ServiceFsmError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::from_kernel(error)
}

/// Encodes a kernel-built record as the shell's `IOValue`.
fn shell_value(
    value: molten_service_fsm_core::denial::Result<molten_preserves_core::model::PackedValue>,
) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(&value.map_err(records_failure)?)
}

/// Reads a shell `IOValue` with a kernel reader.
fn read<T>(
    value: &IoValue,
    reader: fn(&molten_preserves_core::model::PackedValue) -> molten_service_fsm_core::denial::Result<T>,
) -> Result<T> {
    reader(&molten_preserves_shell::packed_from_iovalue(value)?).map_err(records_failure)
}

// r[impl molten.sam_service_records_ledger.spec.explicit_boundaries]
pub fn service_manifest_value(input: &ServiceManifestInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_manifest_value(input))
}

pub fn parse_service_manifest(value: &IoValue) -> Result<ServiceManifest> {
    read(value, molten_service_fsm_core::roster::parse_service_manifest)
}

pub fn service_demand_value(input: &ServiceDemandInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_demand_value(input))
}

pub fn parse_service_demand(value: &IoValue) -> Result<ServiceDemand> {
    read(value, molten_service_fsm_core::roster::parse_service_demand)
}

pub fn service_status_value(input: &ServiceStatusInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_status_value(input))
}

pub fn parse_service_status(value: &IoValue) -> Result<ServiceStatus> {
    read(value, molten_service_fsm_core::roster::parse_service_status)
}

pub fn service_supervisor_value(input: &ServiceSupervisorInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_supervisor_value(input))
}

pub fn parse_service_supervisor(value: &IoValue) -> Result<ServiceSupervisor> {
    read(value, molten_service_fsm_core::roster::parse_service_supervisor)
}

pub fn service_link_value(input: &ServiceLinkInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_link_value(input))
}

pub fn parse_service_link(value: &IoValue) -> Result<ServiceLink> {
    read(value, molten_service_fsm_core::roster::parse_service_link)
}

pub fn service_monitor_value(input: &ServiceMonitorInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_monitor_value(input))
}

pub fn parse_service_monitor(value: &IoValue) -> Result<ServiceMonitor> {
    read(value, molten_service_fsm_core::roster::parse_service_monitor)
}

pub fn service_restart_policy_value(input: &ServiceRestartPolicyInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_restart_policy_value(input))
}

pub fn parse_service_restart_policy(value: &IoValue) -> Result<ServiceRestartPolicy> {
    read(value, molten_service_fsm_core::roster::parse_service_restart_policy)
}

pub fn service_restart_decision_value(input: &ServiceRestartDecisionInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_restart_decision_value(input))
}

pub fn parse_service_restart_decision(value: &IoValue) -> Result<ServiceRestartDecision> {
    read(value, molten_service_fsm_core::roster::parse_service_restart_decision)
}

pub fn service_lifecycle_receipt_value(input: &ServiceLifecycleReceiptInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_lifecycle_receipt_value(input))
}

pub fn parse_service_lifecycle_receipt(value: &IoValue) -> Result<ServiceLifecycleReceipt> {
    read(value, molten_service_fsm_core::roster::parse_service_lifecycle_receipt)
}

pub fn service_cleanup_receipt_value(input: &ServiceCleanupReceiptInput) -> Result<IoValue> {
    shell_value(molten_service_fsm_core::roster::service_cleanup_receipt_value(input))
}

pub fn parse_service_cleanup_receipt(value: &IoValue) -> Result<ServiceCleanupReceipt> {
    read(value, molten_service_fsm_core::roster::parse_service_cleanup_receipt)
}

// r[impl molten.sam_service_records_ledger.spec.canonical_records]
pub fn parse_service_record(value: &IoValue) -> Result<ServiceRecord> {
    read(value, molten_service_fsm_core::roster::parse_service_record)
}

// r[impl molten.sam_service_records_ledger.spec.catalog_redaction]
pub fn service_summary(value: &IoValue) -> Result<String> {
    let has_sensitive_marker = is_sensitive_marker_present(value)?;
    let packed = molten_preserves_shell::packed_from_iovalue(value)?;
    molten_service_fsm_core::roster::service_summary_text(&packed, has_sensitive_marker).map_err(records_failure)
}

fn is_sensitive_marker_present(value: &IoValue) -> Result<bool> {
    let text = molten_preserves_shell::to_text(value)?;
    Ok(["<secret", "<confidential", "<credential", "<private", "<encrypted-ref"]
        .iter()
        .any(|marker| text.contains(marker)))
}
