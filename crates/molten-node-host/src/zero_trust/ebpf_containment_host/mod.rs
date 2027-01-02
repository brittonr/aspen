//! Continuous read-only Linux eBPF host-observation -> capability-gated quarantine -> redacted
//! `ReplayComplete` forensic capture host bridge (`molten-node-host`).
//!
//! Wires DIRECTLY to the canonical pure `#![no_std]` evaluators and witnesses (zero duplicate
//! rescue allowlists, zero caller-asserted authority booleans):
//! - `molten_service_fsm_core::auto_containment::{PROTECTED_RESCUE_ALLOWLIST,
//!   AdmittedAutoContainmentPolicy, evaluate_ebpf_containment, match_verified_protected_rescue}`
//! - `molten_capability_authority_core::zero_trust::AutoContainmentPolicyWitness`
//!
//! Preserves Aspen's read-only eBPF observation boundary (`linux_ebpf_observability.boundary`):
//! OnixOS remains sole owner of BPF program loading and lifecycle; this bridge exposes ZERO BPF
//! loader mutation operations.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]

#[path = "../containment/model.rs"]
mod model;

pub use model::*;

mod imports {
    pub use molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy;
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
}
pub use imports::*;

const RESCUE_ALERT_DOMAIN: &str = "molten.host.protected-rescue-alert.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MantleStorePrefixPolicy {
    Deny,
    Allow,
}

/// Materialize an [`AdmittedAutoContainmentPolicy`] strictly from a non-constructible
/// `molten-capability-authority-core` [`AutoContainmentPolicyWitness`] (validating all 7
/// compile-time [`PROTECTED_RESCUE_ALLOWLIST`] entries through
/// `molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update`).
///
/// # Errors
/// Returns [`ContainmentError::Policy`] if policy validation fails.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn admit_containment_policy_from_witness(
    witness: &molten_capability_authority_core::zero_trust::AutoContainmentPolicyWitness,
    mantle_store_prefix: MantleStorePrefixPolicy,
) -> Result<AdmittedAutoContainmentPolicy, ContainmentError> {
    let is_mantle_store_prefix_allowed = match mantle_store_prefix {
        MantleStorePrefixPolicy::Deny => false,
        MantleStorePrefixPolicy::Allow => true,
    };
    let pins: Vec<molten_service_fsm_core::auto_containment::PinnedRescueBinaryDigest> = witness
        .pinned_rescue_digests()
        .iter()
        .map(|p| molten_service_fsm_core::auto_containment::PinnedRescueBinaryDigest {
            rescue_id: p.rescue_id.clone(),
            immutable_store_path: p.immutable_store_path.clone(),
            binary_digest_ref: p.binary_digest_ref.clone(),
        })
        .collect();
    let update = molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate {
        policy_ref: witness.policy_ref().to_owned(),
        policy_authority_ref: witness.witness_ref().to_owned(),
        is_enabled: witness.is_enabled(),
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: Vec::new(),
        pinned_rescue_digests: pins,
        allow_mantle_store_prefix: is_mantle_store_prefix_allowed,
        revocation_slo_ms: witness.revocation_slo_ms(),
    };
    let admitted = molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update(&update)
        .map_err(ContainmentError::Policy)?;
    debug_assert_eq!(update.policy_ref, witness.policy_ref());
    debug_assert!(!update.is_override_builtin_rescue_requested);
    Ok(admitted)
}

/// Capability-gated host bridge wiring [`LinuxObservationStream`] + pure-core
/// `evaluate_ebpf_containment` -> quarantine port -> `<100 ms` revocation port.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
#[derive(Debug)]
pub struct EbpfContainmentBridge<Q, R> {
    quarantine_port: Q,
    revocation_port: R,
}

impl<Q, R> EbpfContainmentBridge<Q, R>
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
    /// [`AutoContainmentPolicyWitness`] (never caller-asserted booleans).
    ///
    /// - All 7 compile-time [`PROTECTED_RESCUE_ALLOWLIST`] entries verified via immutable
    ///   `/nix/store/...` path + pinned BLAKE3 digest + exact unit & boundary-checked cgroup prefix
    ///   ALWAYS return [`ContainmentOutcome::ProtectedRescueExempt`] with ZERO quarantine or
    ///   revocation calls.
    /// - Disconnected/incomplete [`LinuxObservationStream`] or missing/expired authority witness
    ///   returns [`ContainmentOutcome::AuditOnly`] with ZERO quarantine calls.
    /// - Authorized non-protected triggers execute quarantine (rejecting BPF loader mutation),
    ///   broadcast priority revocation (`<= 100 ms`), and return [`QuarantinedReport`] ready for
    ///   `molten_world_replay::forensic_capsule`.
    ///
    /// # Errors
    /// Returns exact [`ContainmentError`] variants fail-closed on policy error, BPF loader
    /// mutation, SLO breach, or port failure.
    // r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
    // r[impl linux_ebpf_observability.protected_rescue_allowlist]
    pub fn handle_observation(
        &mut self,
        stream: &crate::observability::LinuxObservationStream,
        policy: &AdmittedAutoContainmentPolicy,
        authority_witness: Option<&molten_capability_authority_core::zero_trust::AutoContainmentPolicyWitness>,
        observation: &EbpfContainmentObservation,
        now_secs: u64,
    ) -> Result<ContainmentOutcome, ContainmentError> {
        let mut effective_obs = observation.clone();
        if !matches!(stream.state(), crate::observability::EbpfStreamState::Connected { .. }) {
            effective_obs.window_status = EbpfObservationWindowStatus::PartialLossy;
        }

        let authority_grant = authority_witness.map(|w| ContainmentAuthorityGrant {
            authority_ref: w.witness_ref().to_owned(),
            is_explicit_containment_authority: true,
            forbids_bpf_loader_mutation: w.forbids_bpf_loader_mutation(),
            granted_at_tick: w.granted_at_secs(),
            expires_at_tick: w.expires_at_secs(),
        });

        let decision = molten_service_fsm_core::auto_containment::evaluate_ebpf_containment(
            policy,
            authority_grant.as_ref(),
            &effective_obs,
            now_secs,
        )
        .map_err(ContainmentError::Policy)?;
        debug_assert_eq!(authority_grant.is_some(), authority_witness.is_some());
        debug_assert!(
            matches!(stream.state(), crate::observability::EbpfStreamState::Connected { .. })
                || effective_obs.window_status == EbpfObservationWindowStatus::PartialLossy
        );

        match decision {
            ContainmentDecision::NoActionBenign => Ok(ContainmentOutcome::BenignNoAction),
            ContainmentDecision::ProtectedRescueExempt {
                rescue_id,
                critical_alert_code,
                ..
            } => Ok(ContainmentOutcome::ProtectedRescueExempt {
                rescue_id,
                critical_alert_code,
                readonly_alert_ref: compute_rescue_alert_ref(RescueAlertInput {
                    rescue_id,
                    critical_alert_code,
                    window_ref: &observation.window_ref,
                }),
                quarantine_executed: false,
            }),
            ContainmentDecision::AuditOnlyDenial { reason, trigger_kind } => Ok(ContainmentOutcome::AuditOnly {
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
    ) -> Result<ContainmentOutcome, ContainmentError> {
        // Defense-in-depth: re-verify canonical digest-pinned protected rescue invariant.
        if let Some(protected) =
            molten_service_fsm_core::auto_containment::match_verified_protected_rescue(policy, observation)
        {
            return Ok(ContainmentOutcome::ProtectedRescueExempt {
                rescue_id: protected.rescue_id,
                critical_alert_code: protected.critical_alert_code,
                readonly_alert_ref: compute_rescue_alert_ref(RescueAlertInput {
                    rescue_id: protected.rescue_id,
                    critical_alert_code: protected.critical_alert_code,
                    window_ref: &observation.window_ref,
                }),
                quarantine_executed: false,
            });
        }

        let quarantine_receipt = self.quarantine_port.quarantine_unit(QuarantineUnitRequest {
            unit_name: &plan.target_unit,
            cgroup_path: &plan.target_cgroup,
            authority_ref: &plan.authority_ref,
        })?;
        if quarantine_receipt.mutated_bpf_loader_state {
            return Err(ContainmentError::BpfLoaderMutationForbidden);
        }

        let revocation_receipt = self.revocation_port.revoke_unit_capabilities(&plan)?;
        if revocation_receipt.observed_propagation_ms > plan.revocation_slo_ms {
            return Err(ContainmentError::RevocationSloExceeded {
                observed_ms: revocation_receipt.observed_propagation_ms,
                limit_ms: plan.revocation_slo_ms,
            });
        }
        debug_assert!(!quarantine_receipt.mutated_bpf_loader_state);
        debug_assert!(revocation_receipt.observed_propagation_ms <= plan.revocation_slo_ms);

        Ok(ContainmentOutcome::QuarantinedAndReadyForReplayCapture(Box::new(QuarantinedReport {
            plan,
            quarantine_receipt,
            revocation_receipt,
        })))
    }
}

struct RescueAlertInput<'a> {
    rescue_id: &'a str,
    critical_alert_code: &'a str,
    window_ref: &'a str,
}

fn compute_rescue_alert_ref(input: RescueAlertInput<'_>) -> String {
    let payload = format!("{}\0{}\0{}", input.rescue_id, input.critical_alert_code, input.window_ref);
    molten_core::protocol_oracle::domain_ref(RESCUE_ALERT_DOMAIN, payload.as_bytes())
}
