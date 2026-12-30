//! Imperative capability-gated eBPF auto-containment shell and redacted `ReplayComplete` forensic
//! capsule builder.
//!
//! Preserves Aspen's read-only eBPF observation boundary (`linux_ebpf_observability.boundary`):
//! OnixOS remains sole owner of BPF program loading and lifecycle; this shell exposes ZERO BPF
//! loader mutation methods and executes quarantine ONLY when the pure `#![no_std]` evaluator in
//! [`molten_service_fsm_core::auto_containment`] returns
//! [`molten_service_fsm_core::auto_containment::ContainmentDecision::QuarantineAndRevoke`] under
//! an active [`molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant`].

#[path = "auto_containment/executor.rs"]
mod executor;
#[path = "auto_containment/model.rs"]
mod model;
#[cfg(test)]
#[path = "auto_containment/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "auto_containment/testsupport.rs"]
mod testsupport;

pub use executor::AutoContainmentShell;
pub use executor::build_redacted_forensic_capsule;
pub use model::ContainmentExecutionReport;
pub use model::EBPF_CONFIDENTIALITY_CONTRACT_REF;
pub use model::ForensicCapsuleStorePort;
pub use model::ForensicRetentionHoldReceipt;
pub use model::QuarantinedAndCapturedReport;
pub use model::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA;
pub use model::ReplayCompleteForensicCapsule;
pub use model::RevocationBroadcastPort;
pub use model::RevocationBroadcastReceipt;
pub use model::UnitQuarantinePort;
pub use model::UnitQuarantineReceipt;
