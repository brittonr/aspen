//! Shell facade over the kernel's canonical service records.
//!
//! The record types, builders and readers live in `molten_service_fsm_core::roster` on
//! `PackedValue`. This module keeps the `IOValue` signatures callers use, converting at the
//! boundary, and keeps the one rule that reads rendered text: `unit_summary` scans a record's
//! text form for sensitive markers before the kernel renders the summary.

mod core_types {
    mod entities {
        pub use molten_service_fsm_core::roster::UnitDemand;
        pub use molten_service_fsm_core::roster::UnitDemandInput;
        pub use molten_service_fsm_core::roster::UnitLink;
        pub use molten_service_fsm_core::roster::UnitLinkInput;
        pub use molten_service_fsm_core::roster::UnitManifest;
        pub use molten_service_fsm_core::roster::UnitManifestInput;
        pub use molten_service_fsm_core::roster::UnitMonitor;
        pub use molten_service_fsm_core::roster::UnitMonitorInput;
        pub use molten_service_fsm_core::roster::UnitRecord;
        pub use molten_service_fsm_core::roster::UnitStatus;
        pub use molten_service_fsm_core::roster::UnitStatusInput;
    }

    mod outcomes {
        pub use molten_service_fsm_core::roster::UnitCleanupReceipt;
        pub use molten_service_fsm_core::roster::UnitCleanupReceiptInput;
        pub use molten_service_fsm_core::roster::UnitLifecycleReceipt;
        pub use molten_service_fsm_core::roster::UnitLifecycleReceiptInput;
        pub use molten_service_fsm_core::roster::UnitRestartDecision;
        pub use molten_service_fsm_core::roster::UnitRestartDecisionInput;
        pub use molten_service_fsm_core::roster::UnitRestartPolicy;
        pub use molten_service_fsm_core::roster::UnitRestartPolicyInput;
        pub use molten_service_fsm_core::roster::UnitSupervisor;
        pub use molten_service_fsm_core::roster::UnitSupervisorInput;
    }

    pub use self::entities::*;
    pub use self::outcomes::*;
}

mod codecs {
    mod entity_ops {
        use super::super::*;

        // r[impl molten.sam_service_records_ledger.spec.explicit_boundaries]
        pub fn unit_manifest_value(input: &UnitManifestInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_manifest_value(input))
        }

        pub fn parse_unit_manifest(value: &IoValue) -> Result<UnitManifest> {
            read(value, molten_service_fsm_core::roster::parse_unit_manifest)
        }

        pub fn unit_demand_value(input: &UnitDemandInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_demand_value(input))
        }

        pub fn parse_unit_demand(value: &IoValue) -> Result<UnitDemand> {
            read(value, molten_service_fsm_core::roster::parse_unit_demand)
        }

        pub fn unit_status_value(input: &UnitStatusInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_status_value(input))
        }

        pub fn parse_unit_status(value: &IoValue) -> Result<UnitStatus> {
            read(value, molten_service_fsm_core::roster::parse_unit_status)
        }

        pub fn unit_supervisor_value(input: &UnitSupervisorInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_supervisor_value(input))
        }

        pub fn parse_unit_supervisor(value: &IoValue) -> Result<UnitSupervisor> {
            read(value, molten_service_fsm_core::roster::parse_unit_supervisor)
        }

        pub fn unit_link_value(input: &UnitLinkInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_link_value(input))
        }

        pub fn parse_unit_link(value: &IoValue) -> Result<UnitLink> {
            read(value, molten_service_fsm_core::roster::parse_unit_link)
        }

        pub fn unit_monitor_value(input: &UnitMonitorInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_monitor_value(input))
        }

        pub fn parse_unit_monitor(value: &IoValue) -> Result<UnitMonitor> {
            read(value, molten_service_fsm_core::roster::parse_unit_monitor)
        }
    }

    mod runtime_ops {
        use super::super::*;

        pub fn unit_restart_policy_value(input: &UnitRestartPolicyInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_restart_policy_value(input))
        }

        pub fn parse_unit_restart_policy(value: &IoValue) -> Result<UnitRestartPolicy> {
            read(value, molten_service_fsm_core::roster::parse_unit_restart_policy)
        }

        pub fn unit_restart_decision_value(input: &UnitRestartDecisionInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_restart_decision_value(input))
        }

        pub fn parse_unit_restart_decision(value: &IoValue) -> Result<UnitRestartDecision> {
            read(value, molten_service_fsm_core::roster::parse_unit_restart_decision)
        }

        pub fn unit_lifecycle_receipt_value(input: &UnitLifecycleReceiptInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_lifecycle_receipt_value(input))
        }

        pub fn parse_unit_lifecycle_receipt(value: &IoValue) -> Result<UnitLifecycleReceipt> {
            read(value, molten_service_fsm_core::roster::parse_unit_lifecycle_receipt)
        }

        pub fn unit_cleanup_receipt_value(input: &UnitCleanupReceiptInput) -> Result<IoValue> {
            boundary_value(molten_service_fsm_core::roster::unit_cleanup_receipt_value(input))
        }

        pub fn parse_unit_cleanup_receipt(value: &IoValue) -> Result<UnitCleanupReceipt> {
            read(value, molten_service_fsm_core::roster::parse_unit_cleanup_receipt)
        }

        // r[impl molten.sam_service_records_ledger.spec.canonical_records]
        pub fn parse_unit_record(value: &IoValue) -> Result<UnitRecord> {
            read(value, molten_service_fsm_core::roster::parse_unit_record)
        }

        // r[impl molten.sam_service_records_ledger.spec.catalog_redaction]
        pub fn unit_summary(value: &IoValue) -> Result<String> {
            let redaction = if is_sensitive_marker_present(value)? {
                molten_service_fsm_core::roster::SummaryRedaction::Redacted
            } else {
                molten_service_fsm_core::roster::SummaryRedaction::Clear
            };
            let packed = molten_preserves_shell::packed_from_iovalue(value)?;
            molten_service_fsm_core::roster::unit_summary_text(&packed, redaction).map_err(records_failure)
        }
    }

    pub use self::entity_ops::*;
    pub use self::runtime_ops::*;
}

pub use self::codecs::*;
pub use self::core_types::*;

type IoValue = preserves::IOValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

#[cfg(test)]
mod tests;

/// Converts a service record kernel denial into the shell failure it always was, keeping its class
/// and message.
pub fn records_failure(error: molten_service_fsm_core::denial::KernelError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::from_kernel(error)
}

/// Encodes a kernel-built record as the shell's `IOValue`.
fn boundary_value(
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

fn is_sensitive_marker_present(value: &IoValue) -> Result<bool> {
    let text = molten_preserves_shell::to_text(value)?;
    Ok(["<secret", "<confidential", "<credential", "<private", "<encrypted-ref"]
        .iter()
        .any(|marker| text.contains(marker)))
}
