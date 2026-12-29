//! Continuous read-only Linux eBPF host-observation -> capability-gated quarantine -> redacted
//! `ReplayComplete` forensic capture host bridge (`molten-node-host`).
//!
//! Wires DIRECTLY to the canonical pure `#![no_std]` evaluators and witnesses (zero duplicate
//! rescue allowlists, zero caller-asserted authority booleans):
//! - `molten_service_fsm_core::auto_containment::{PROTECTED_RESCUE_ALLOWLIST,
//!   AdmittedAutoContainmentPolicy, evaluate_ebpf_containment, match_verified_protected_rescue}`
//! - `molten_capability_authority_core::zero_trust::AutoContainmentPolicyAuthorityWitness`
//!
//! Preserves Aspen's read-only eBPF observation boundary (`linux_ebpf_observability.boundary`):
//! OnixOS remains sole owner of BPF program loading and lifecycle; this bridge exposes ZERO BPF
//! loader mutation operations.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]

use molten_capability_authority_core::zero_trust::AutoContainmentPolicyAuthorityWitness;
use molten_core::protocol_oracle::domain_ref;
pub use molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy;
use molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate;
pub use molten_service_fsm_core::auto_containment::ContainmentActionPlan;
pub use molten_service_fsm_core::auto_containment::ContainmentAuditReason;
pub use molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant;
pub use molten_service_fsm_core::auto_containment::ContainmentDecision;
pub use molten_service_fsm_core::auto_containment::ContainmentPolicyError;
pub use molten_service_fsm_core::auto_containment::EbpfContainmentObservation;
pub use molten_service_fsm_core::auto_containment::EbpfContainmentTriggerKind;
pub use molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus;
pub use molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS;
pub use molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST;
use molten_service_fsm_core::auto_containment::PinnedRescueBinaryDigest;
use molten_service_fsm_core::auto_containment::evaluate_ebpf_containment;
use molten_service_fsm_core::auto_containment::match_verified_protected_rescue;
use molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update;

use crate::observability::EbpfStreamState;
use crate::observability::LinuxHostObservationStream;

const RESCUE_ALERT_DOMAIN: &str = "molten.host.protected-rescue-alert.v1";

/// Receipt emitted by a host unit quarantine port (freeze/network-isolate ONLY; zero BPF loader
/// mutation methods).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostUnitQuarantineReceipt {
    pub unit_name: String,
    pub cgroup_path: String,
    pub authority_ref: String,
    pub is_frozen_and_isolated: bool,
    pub mutated_bpf_loader_state: bool,
    pub quarantine_receipt_ref: String,
}

/// Receipt emitted by the host priority revocation dispatcher (`molten/observe/1`, `<100 ms`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostContainmentRevocationReceipt {
    pub plan_ref: String,
    pub revoked_capability_count: u64,
    pub fenced_stream_count: u64,
    pub retracted_assertion_count: u64,
    pub observed_propagation_ms: u64,
    pub revocation_receipt_ref: String,
}

/// Capability-gated host quarantine port (zero BPF program load/attach/detach/mutate methods).
pub trait HostUnitQuarantinePort {
    fn quarantine_unit(
        &mut self,
        unit_name: &str,
        cgroup_path: &str,
        authority_ref: &str,
    ) -> Result<HostUnitQuarantineReceipt, HostContainmentError>;
}

/// Priority revocation fan-out port invoked when a non-protected unit is quarantined.
pub trait HostContainmentRevocationPort {
    fn revoke_unit_capabilities(
        &mut self,
        plan: &ContainmentActionPlan,
    ) -> Result<HostContainmentRevocationReceipt, HostContainmentError>;
}

/// Typed fail-closed errors for host eBPF auto-containment wiring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostContainmentError {
    Policy(ContainmentPolicyError),
    BpfLoaderMutationForbidden,
    RevocationSloExceeded { observed_ms: u64, limit_ms: u64 },
    QuarantinePortFailed(String),
    RevocationPortFailed(String),
}

impl core::fmt::Display for HostContainmentError {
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

impl core::error::Error for HostContainmentError {}

/// Bundled execution receipts emitted when a non-protected offending unit is quarantined and
/// revoked, ready to hand directly into `molten_world_replay::forensic_capsule`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostQuarantinedReport {
    pub plan: ContainmentActionPlan,
    pub quarantine_receipt: HostUnitQuarantineReceipt,
    pub revocation_receipt: HostContainmentRevocationReceipt,
}

/// Outcome of evaluating a read-only eBPF observation through [`HostEbpfContainmentBridge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostContainmentOutcome {
    BenignNoAction,
    ProtectedRescueExempt {
        rescue_id: &'static str,
        critical_alert_code: &'static str,
        readonly_alert_ref: String,
        quarantine_executed: bool,
    },
    AuditOnly {
        reason: ContainmentAuditReason,
        trigger_kind: Option<EbpfContainmentTriggerKind>,
        quarantine_executed: bool,
    },
    QuarantinedAndReadyForReplayCapture(Box<HostQuarantinedReport>),
}

/// Materialize an [`AdmittedAutoContainmentPolicy`] strictly from a non-constructible
/// `molten-capability-authority-core` [`AutoContainmentPolicyAuthorityWitness`] (validating all 7
/// compile-time [`PROTECTED_RESCUE_ALLOWLIST`] entries through
/// `molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update`).
///
/// # Errors
/// Returns [`HostContainmentError::Policy`] if policy validation fails.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn admit_host_containment_policy_from_witness(
    witness: &AutoContainmentPolicyAuthorityWitness,
    allow_mantle_store_prefix: bool,
) -> Result<AdmittedAutoContainmentPolicy, HostContainmentError> {
    let pins: Vec<PinnedRescueBinaryDigest> = witness
        .pinned_rescue_digests()
        .iter()
        .map(|p| PinnedRescueBinaryDigest {
            rescue_id: p.rescue_id.clone(),
            immutable_store_path: p.immutable_store_path.clone(),
            binary_digest_ref: p.binary_digest_ref.clone(),
        })
        .collect();
    let update = AutoContainmentPolicyUpdate {
        policy_ref: witness.policy_ref().to_owned(),
        policy_authority_ref: witness.witness_ref().to_owned(),
        is_enabled: witness.is_enabled(),
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: Vec::new(),
        pinned_rescue_digests: pins,
        allow_mantle_store_prefix,
        revocation_slo_ms: witness.revocation_slo_ms(),
    };
    validate_auto_containment_policy_update(&update).map_err(HostContainmentError::Policy)
}

/// Capability-gated host bridge wiring [`LinuxHostObservationStream`] + pure-core
/// `evaluate_ebpf_containment` -> quarantine port -> `<100 ms` revocation port.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
#[derive(Debug)]
pub struct HostEbpfContainmentBridge<Q, R> {
    quarantine_port: Q,
    revocation_port: R,
}

impl<Q, R> HostEbpfContainmentBridge<Q, R>
where
    Q: HostUnitQuarantinePort,
    R: HostContainmentRevocationPort,
{
    #[must_use]
    pub const fn new(quarantine_port: Q, revocation_port: R) -> Self {
        Self {
            quarantine_port,
            revocation_port,
        }
    }

    #[must_use]
    pub const fn quarantine_port(&self) -> &Q {
        &self.quarantine_port
    }

    #[must_use]
    pub const fn revocation_port(&self) -> &R {
        &self.revocation_port
    }

    /// Evaluate a read-only eBPF observation through the canonical `#![no_std]` evaluator
    /// [`evaluate_ebpf_containment`] using a non-constructible
    /// [`AutoContainmentPolicyAuthorityWitness`] (never caller-asserted booleans).
    ///
    /// - All 7 compile-time [`PROTECTED_RESCUE_ALLOWLIST`] entries verified via immutable
    ///   `/nix/store/...` path + pinned BLAKE3 digest + exact unit & boundary-checked cgroup prefix
    ///   ALWAYS return [`HostContainmentOutcome::ProtectedRescueExempt`] with ZERO quarantine or
    ///   revocation calls.
    /// - Disconnected/incomplete [`LinuxHostObservationStream`] or missing/expired authority
    ///   witness returns [`HostContainmentOutcome::AuditOnly`] with ZERO quarantine calls.
    /// - Authorized non-protected triggers execute quarantine (rejecting BPF loader mutation),
    ///   broadcast priority revocation (`<= 100 ms`), and return [`HostQuarantinedReport`] ready
    ///   for `molten_world_replay::forensic_capsule`.
    ///
    /// # Errors
    /// Returns exact [`HostContainmentError`] variants fail-closed on policy error, BPF loader
    /// mutation, SLO breach, or port failure.
    // r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
    // r[impl linux_ebpf_observability.protected_rescue_allowlist]
    pub fn handle_observation(
        &mut self,
        stream: &LinuxHostObservationStream,
        policy: &AdmittedAutoContainmentPolicy,
        authority_witness: Option<&AutoContainmentPolicyAuthorityWitness>,
        observation: &EbpfContainmentObservation,
        now_secs: u64,
    ) -> Result<HostContainmentOutcome, HostContainmentError> {
        let mut effective_obs = observation.clone();
        if !matches!(stream.state(), EbpfStreamState::Connected { .. }) {
            effective_obs.window_status = EbpfObservationWindowStatus::PartialLossy;
        }

        let authority_grant = authority_witness.map(|w| ContainmentAuthorityGrant {
            authority_ref: w.witness_ref().to_owned(),
            is_explicit_containment_authority: true,
            forbids_bpf_loader_mutation: w.forbids_bpf_loader_mutation(),
            granted_at_tick: w.granted_at_secs(),
            expires_at_tick: w.expires_at_secs(),
        });

        let decision = evaluate_ebpf_containment(policy, authority_grant.as_ref(), &effective_obs, now_secs)
            .map_err(HostContainmentError::Policy)?;

        match decision {
            ContainmentDecision::NoActionBenign => Ok(HostContainmentOutcome::BenignNoAction),
            ContainmentDecision::ProtectedRescueExempt {
                rescue_id,
                critical_alert_code,
                ..
            } => Ok(HostContainmentOutcome::ProtectedRescueExempt {
                rescue_id,
                critical_alert_code,
                readonly_alert_ref: compute_rescue_alert_ref(rescue_id, critical_alert_code, &observation.window_ref),
                quarantine_executed: false,
            }),
            ContainmentDecision::AuditOnlyDenial { reason, trigger_kind } => Ok(HostContainmentOutcome::AuditOnly {
                reason,
                trigger_kind,
                quarantine_executed: false,
            }),
            ContainmentDecision::QuarantineAndRevoke(plan) => {
                self.execute_quarantine_and_revoke(policy, observation, *plan)
            }
        }
    }

    fn execute_quarantine_and_revoke(
        &mut self,
        policy: &AdmittedAutoContainmentPolicy,
        observation: &EbpfContainmentObservation,
        plan: ContainmentActionPlan,
    ) -> Result<HostContainmentOutcome, HostContainmentError> {
        // Defense-in-depth: re-verify canonical digest-pinned protected rescue invariant.
        if let Some(protected) = match_verified_protected_rescue(policy, observation) {
            return Ok(HostContainmentOutcome::ProtectedRescueExempt {
                rescue_id: protected.rescue_id,
                critical_alert_code: protected.critical_alert_code,
                readonly_alert_ref: compute_rescue_alert_ref(
                    protected.rescue_id,
                    protected.critical_alert_code,
                    &observation.window_ref,
                ),
                quarantine_executed: false,
            });
        }

        let quarantine_receipt =
            self.quarantine_port.quarantine_unit(&plan.target_unit, &plan.target_cgroup, &plan.authority_ref)?;
        if quarantine_receipt.mutated_bpf_loader_state {
            return Err(HostContainmentError::BpfLoaderMutationForbidden);
        }

        let revocation_receipt = self.revocation_port.revoke_unit_capabilities(&plan)?;
        if revocation_receipt.observed_propagation_ms > plan.revocation_slo_ms {
            return Err(HostContainmentError::RevocationSloExceeded {
                observed_ms: revocation_receipt.observed_propagation_ms,
                limit_ms: plan.revocation_slo_ms,
            });
        }

        Ok(HostContainmentOutcome::QuarantinedAndReadyForReplayCapture(Box::new(HostQuarantinedReport {
            plan,
            quarantine_receipt,
            revocation_receipt,
        })))
    }
}

fn compute_rescue_alert_ref(rescue_id: &str, critical_alert_code: &str, window_ref: &str) -> String {
    let payload = format!("{rescue_id}\0{critical_alert_code}\0{window_ref}");
    domain_ref(RESCUE_ALERT_DOMAIN, payload.as_bytes())
}
