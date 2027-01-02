//! Receipt, port, error, and outcome types for [`super::EbpfContainmentBridge`].

/// Receipt emitted by a host unit quarantine port (freeze/network-isolate ONLY; zero BPF loader
/// mutation methods).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitQuarantineReceipt {
    pub unit_name: String,
    pub cgroup_path: String,
    pub authority_ref: String,
    pub is_frozen_and_isolated: bool,
    pub mutated_bpf_loader_state: bool,
    pub quarantine_receipt_ref: String,
}

/// Receipt emitted by the host priority revocation dispatcher (`molten/observe/1`, `<100 ms`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainmentRevocationReceipt {
    pub plan_ref: String,
    pub revoked_capability_count: u64,
    pub fenced_stream_count: u64,
    pub retracted_assertion_count: u64,
    pub observed_propagation_ms: u64,
    pub revocation_receipt_ref: String,
}

/// Target unit, cgroup path, and authorizing policy ref for a host unit quarantine request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuarantineUnitRequest<'a> {
    pub unit_name: &'a str,
    pub cgroup_path: &'a str,
    pub authority_ref: &'a str,
}

/// Capability-gated host quarantine port (zero BPF program load/attach/detach/mutate methods).
pub trait HostUnitQuarantinePort {
    fn quarantine_unit(
        &mut self,
        request: QuarantineUnitRequest<'_>,
    ) -> Result<UnitQuarantineReceipt, ContainmentError>;
}

/// Priority revocation fan-out port invoked when a non-protected unit is quarantined.
pub trait HostContainmentRevocationPort {
    fn revoke_unit_capabilities(
        &mut self,
        plan: &super::ContainmentActionPlan,
    ) -> Result<ContainmentRevocationReceipt, ContainmentError>;
}

/// Typed fail-closed errors for host eBPF auto-containment wiring.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContainmentError {
    Policy(super::ContainmentPolicyError),
    BpfLoaderMutationForbidden,
    RevocationSloExceeded { observed_ms: u64, limit_ms: u64 },
    QuarantinePortFailed(String),
    RevocationPortFailed(String),
}

impl core::fmt::Display for ContainmentError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Policy(err) => write!(f, "eBPF auto-containment policy error: {}", err.code()),
            Self::BpfLoaderMutationForbidden => {
                f.write_str("read-only eBPF boundary violated: BPF loader mutation is strictly forbidden")
            }
            Self::RevocationSloExceeded { observed_ms, limit_ms } => {
                write!(f, "containment revocation latency {observed_ms}ms exceeded <={limit_ms}ms SLO")
            }
            Self::QuarantinePortFailed(msg) => write!(f, "unit quarantine port failed: {msg}"),
            Self::RevocationPortFailed(msg) => write!(f, "containment revocation port failed: {msg}"),
        }
    }
}

impl core::error::Error for ContainmentError {}

/// Bundled execution receipts emitted when a non-protected offending unit is quarantined and
/// revoked, ready to hand directly into `molten_world_replay::forensic_capsule`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantinedReport {
    pub plan: super::ContainmentActionPlan,
    pub quarantine_receipt: UnitQuarantineReceipt,
    pub revocation_receipt: ContainmentRevocationReceipt,
}

/// Outcome of evaluating a read-only eBPF observation through [`super::EbpfContainmentBridge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentOutcome {
    BenignNoAction,
    ProtectedRescueExempt {
        rescue_id: &'static str,
        critical_alert_code: &'static str,
        readonly_alert_ref: String,
        quarantine_executed: bool,
    },
    AuditOnly {
        reason: super::ContainmentAuditReason,
        trigger_kind: Option<super::EbpfContainmentTriggerKind>,
        quarantine_executed: bool,
    },
    QuarantinedAndReadyForReplayCapture(Box<QuarantinedReport>),
}
