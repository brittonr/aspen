//! Receipt, port, and execution-report types for capability-gated eBPF auto-containment.

/// Canonical schema tag for redacted `ReplayComplete` forensic capsules.
pub const REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA: &str = "molten.forensic.replay-complete-capsule.v1";
/// Confidentiality contract reference enforced on every forensic capsule.
pub const EBPF_CONFIDENTIALITY_CONTRACT_REF: &str = "linux_ebpf_observability.confidentiality.v1";

/// Receipt emitted by [`UnitQuarantinePort::quarantine_unit`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitQuarantineReceipt {
    pub unit_name: String,
    pub cgroup_path: String,
    pub authority_ref: String,
    pub is_frozen_and_network_isolated: bool,
    pub mutated_bpf_loader_state: bool,
    pub quarantine_receipt_ref: String,
}

/// Receipt emitted by [`RevocationBroadcastPort::broadcast_revocation`] over `molten/observe/1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevocationBroadcastReceipt {
    pub plan_ref: String,
    pub revoked_lease_count: u64,
    pub revoked_session_count: u64,
    pub fenced_stream_count: u64,
    pub retracted_assertion_count: u64,
    pub observed_propagation_ms: u64,
    pub revocation_receipt_ref: String,
}

/// Redacted `ReplayComplete` forensic capsule pinned under `molten-retention-core` forensic hold.
///
/// Strictly excludes raw secrets, private keys, environment variables, and unredacted
/// command-line/payload bytes per `linux_ebpf_observability.confidentiality`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayCompleteForensicCapsule {
    pub schema: String,
    pub capsule_ref: String,
    pub trigger_window_ref: String,
    pub plan_ref: String,
    pub redacted_unit_name: String,
    pub redacted_cgroup_class: String,
    pub trigger_class: String,
    pub observed_digest_ref: Option<String>,
    pub expected_digest_ref: Option<String>,
    pub revocation_receipt_ref: String,
    pub replay_boundary_ref: String,
    pub confidentiality_contract_ref: String,
    pub is_retention_hold_pinned: bool,
    pub contains_raw_secrets_or_cmdline: bool,
}

/// Receipt emitted when a [`ReplayCompleteForensicCapsule`] is persisted and pinned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForensicRetentionHoldReceipt {
    pub capsule_ref: String,
    pub retention_hold_ref: String,
    pub is_pinned: bool,
}

/// Explicitly capability-gated host unit quarantine port (freeze/network-isolate ONLY; zero BPF
/// program load/attach/detach/mutate methods).
pub trait UnitQuarantinePort {
    fn quarantine_unit(
        &mut self,
        unit_name: &str,
        cgroup_path: &str,
        authority_ref: &str,
    ) -> Result<UnitQuarantineReceipt, String>;
}

/// Priority revocation fan-out port broadcasting over `molten/observe/1` (`<100 ms` SLO).
pub trait RevocationBroadcastPort {
    fn broadcast_revocation(
        &mut self,
        plan: &molten_service_fsm_core::auto_containment::ContainmentActionPlan,
    ) -> Result<RevocationBroadcastReceipt, String>;
}

/// Forensic capsule persistence & retention-hold pinning port (`molten-world-replay` +
/// `molten-retention-core`).
pub trait ForensicCapsuleStorePort {
    fn persist_and_pin_capsule(
        &mut self,
        capsule: &ReplayCompleteForensicCapsule,
    ) -> Result<ForensicRetentionHoldReceipt, String>;
}

/// Bundled execution receipts for a quarantined offending unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantinedAndCapturedReport {
    pub plan: molten_service_fsm_core::auto_containment::ContainmentActionPlan,
    pub quarantine_receipt: UnitQuarantineReceipt,
    pub revocation_receipt: RevocationBroadcastReceipt,
    pub capsule: ReplayCompleteForensicCapsule,
    pub retention_hold: ForensicRetentionHoldReceipt,
}

/// Execution report returned by [`super::executor::AutoContainmentEnforcer::process_observation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentExecutionReport {
    BenignNoAction,
    ProtectedRescueExempt {
        rescue_id: &'static str,
        critical_alert_code: &'static str,
        readonly_forensic_ref: String,
        quarantine_executed: bool,
    },
    AuditOnly {
        reason: molten_service_fsm_core::auto_containment::ContainmentAuditReason,
        trigger_kind: Option<molten_service_fsm_core::auto_containment::EbpfContainmentTriggerKind>,
        quarantine_executed: bool,
    },
    QuarantinedAndCaptured(Box<QuarantinedAndCapturedReport>),
}
