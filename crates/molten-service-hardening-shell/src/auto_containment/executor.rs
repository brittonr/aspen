//! Capability-gated auto-containment shell and redacted forensic capsule builder.

fn field_string(
    label: molten_preserves_core::view::FieldLabel<'_>,
    value: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label.0, vec![molten_preserves_core::build::string(value)])
}

/// Request identifying the host unit, cgroup path, and authority ref for
/// [`super::model::UnitQuarantinePort`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuarantineUnitRequest<'a> {
    pub unit_name: &'a str,
    pub cgroup_path: &'a str,
    pub authority_ref: &'a str,
}

/// Capability-gated imperative auto-containment shell wired to read-only eBPF observations.
#[derive(Debug)]
pub struct AutoContainmentEnforcer<Q, R, F> {
    quarantine_port: Q,
    revocation_port: R,
    forensic_port: F,
}

impl<Q, R, F> AutoContainmentEnforcer<Q, R, F>
where
    Q: super::model::UnitQuarantinePort,
    R: super::model::RevocationBroadcastPort,
    F: super::model::ForensicCapsuleStorePort,
{
    #[must_use]
    pub const fn new(quarantine_port: Q, revocation_port: R, forensic_port: F) -> Self {
        Self {
            quarantine_port,
            revocation_port,
            forensic_port,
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

    #[must_use]
    pub const fn forensic_port(&self) -> &F {
        &self.forensic_port
    }

    /// Evaluate a read-only eBPF observation through the pure `#![no_std]` policy kernel and
    /// execute quarantine, revocation, and redacted `ReplayComplete` forensic capsule capture
    /// strictly for authorized non-protected triggers.
    ///
    /// # Errors
    /// Returns a diagnostic if observation validation, port execution, redaction, or BPF
    /// read-only invariants fail.
    // r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
    // r[impl linux_ebpf_observability.protected_rescue_allowlist]
    pub fn process_observation(
        &mut self,
        policy: &molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy,
        authority: Option<&molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant>,
        observation: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
        now_tick: u64,
    ) -> Result<super::model::ContainmentExecutionReport, String> {
        let decision = molten_service_fsm_core::auto_containment::evaluate_ebpf_containment(
            policy,
            authority,
            observation,
            now_tick,
        )
        .map_err(|err| format!("eBPF auto-containment policy evaluation failed: {}", err.code()))?;
        debug_assert!(!observation.unit_name.is_empty());
        debug_assert!(!observation.window_ref.is_empty());

        match decision {
            molten_service_fsm_core::auto_containment::ContainmentDecision::NoActionBenign => {
                Ok(super::model::ContainmentExecutionReport::BenignNoAction)
            }
            molten_service_fsm_core::auto_containment::ContainmentDecision::ProtectedRescueExempt {
                rescue_id,
                critical_alert_code,
                allow_readonly_forensic_capture,
            } => {
                let readonly_forensic_ref = if allow_readonly_forensic_capture {
                    compute_readonly_alert_ref(ReadonlyAlertSpec {
                        rescue_id,
                        alert_code: critical_alert_code,
                        window_ref: &observation.window_ref,
                    })
                } else {
                    String::from("none")
                };
                Ok(super::model::ContainmentExecutionReport::ProtectedRescueExempt {
                    rescue_id,
                    critical_alert_code,
                    readonly_forensic_ref,
                    quarantine_executed: false,
                })
            }
            molten_service_fsm_core::auto_containment::ContainmentDecision::AuditOnlyDenial {
                reason,
                trigger_kind,
            } => Ok(super::model::ContainmentExecutionReport::AuditOnly {
                reason,
                trigger_kind,
                quarantine_executed: false,
            }),
            molten_service_fsm_core::auto_containment::ContainmentDecision::QuarantineAndRevoke(plan) => {
                self.execute_quarantine_and_capture(policy, observation, plan)
            }
        }
    }

    fn execute_quarantine_and_capture(
        &mut self,
        policy: &molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy,
        observation: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
        plan: Box<molten_service_fsm_core::auto_containment::ContainmentActionPlan>,
    ) -> Result<super::model::ContainmentExecutionReport, String> {
        // Defense-in-depth: re-verify protected rescue invariant before touching quarantine port.
        if let Some(protected) =
            molten_service_fsm_core::auto_containment::match_verified_protected_rescue(policy, observation)
        {
            return Ok(super::model::ContainmentExecutionReport::ProtectedRescueExempt {
                rescue_id: protected.rescue_id,
                critical_alert_code: protected.critical_alert_code,
                readonly_forensic_ref: compute_readonly_alert_ref(ReadonlyAlertSpec {
                    rescue_id: protected.rescue_id,
                    alert_code: protected.critical_alert_code,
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
            return Err(String::from("quarantine port violated read-only eBPF boundary by mutating BPF loader state"));
        }

        let revocation_receipt = self.revocation_port.broadcast_revocation(&plan)?;
        if revocation_receipt.observed_propagation_ms
            > molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS
        {
            return Err(format!(
                "revocation broadcast latency {}ms exceeded hard <= {}ms SLO",
                revocation_receipt.observed_propagation_ms,
                molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS
            ));
        }

        let capsule = build_redacted_forensic_capsule(&plan, observation, &revocation_receipt)?;
        let retention_hold = self.forensic_port.persist_and_pin_capsule(&capsule)?;
        if !retention_hold.is_pinned {
            return Err(String::from("forensic capsule retention hold failed to pin"));
        }
        debug_assert!(!quarantine_receipt.mutated_bpf_loader_state);
        debug_assert!(retention_hold.is_pinned);

        Ok(super::model::ContainmentExecutionReport::QuarantinedAndCaptured(Box::new(
            super::model::QuarantinedAndCapturedReport {
                plan: *plan,
                quarantine_receipt,
                revocation_receipt,
                capsule,
                retention_hold,
            },
        )))
    }
}

/// Build a redacted [`super::model::ReplayCompleteForensicCapsule`] strictly adhering to
/// `linux_ebpf_observability.confidentiality` (zero raw secrets, private keys, cmdline args, or
/// unapproved payload bytes).
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
pub fn build_redacted_forensic_capsule(
    plan: &molten_service_fsm_core::auto_containment::ContainmentActionPlan,
    observation: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
    revocation_receipt: &super::model::RevocationBroadcastReceipt,
) -> Result<super::model::ReplayCompleteForensicCapsule, String> {
    let redacted_unit_name = sanitize_identifier(&plan.target_unit)?;
    let redacted_cgroup_class = sanitize_identifier(&plan.target_cgroup)?;
    let label = molten_preserves_core::view::FieldLabel;
    let replay_boundary_val = molten_preserves_core::build::record("forensic-replay-boundary-v1", vec![
        molten_preserves_core::build::string(super::model::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        field_string(label("window"), &observation.window_ref),
        field_string(label("plan"), &plan.plan_ref),
        field_string(label("revocation"), &revocation_receipt.revocation_receipt_ref),
    ]);
    let replay_boundary_ref = molten_preserves_core::build::canonical_hash(&replay_boundary_val);
    let capsule_val = molten_preserves_core::build::record("replay-complete-forensic-capsule-v1", vec![
        molten_preserves_core::build::string(super::model::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        field_string(label("window"), &observation.window_ref),
        field_string(label("plan"), &plan.plan_ref),
        field_string(label("unit"), &redacted_unit_name),
        field_string(label("cgroup"), &redacted_cgroup_class),
        field_string(label("trigger"), plan.trigger_kind.as_str()),
        field_string(label("revocation"), &revocation_receipt.revocation_receipt_ref),
        field_string(label("replay-boundary"), &replay_boundary_ref),
    ]);
    let capsule_ref = molten_preserves_core::build::canonical_hash(&capsule_val);
    debug_assert!(!redacted_unit_name.is_empty());
    debug_assert!(!capsule_ref.is_empty());

    Ok(super::model::ReplayCompleteForensicCapsule {
        schema: super::model::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA.to_owned(),
        capsule_ref,
        trigger_window_ref: observation.window_ref.clone(),
        plan_ref: plan.plan_ref.clone(),
        redacted_unit_name,
        redacted_cgroup_class,
        trigger_class: plan.trigger_kind.as_str().to_owned(),
        observed_digest_ref: observation.observed_binary_digest_ref.clone(),
        expected_digest_ref: observation.expected_binary_digest_ref.clone(),
        revocation_receipt_ref: revocation_receipt.revocation_receipt_ref.clone(),
        replay_boundary_ref,
        confidentiality_contract_ref: super::model::EBPF_CONFIDENTIALITY_CONTRACT_REF.to_owned(),
        is_retention_hold_pinned: true,
        contains_raw_secrets_or_cmdline: false,
    })
}

fn sanitize_identifier(raw: &str) -> Result<String, String> {
    const FORBIDDEN_SECRET_MARKERS: [&str; 5] = ["begin private key", "password=", "secret=", "token=", "bearer "];
    let lower = raw.to_ascii_lowercase();
    if FORBIDDEN_SECRET_MARKERS.iter().any(|marker| lower.contains(marker)) {
        return Err(String::from("refusing to include secret-like payload inside forensic capsule"));
    }
    let clean: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '/' | '@' | '\\'))
        .collect();
    if clean.is_empty() {
        return Err(String::from("redacted forensic identifier must not be empty"));
    }
    Ok(clean)
}

struct ReadonlyAlertSpec<'a> {
    rescue_id: &'a str,
    alert_code: &'a str,
    window_ref: &'a str,
}

fn compute_readonly_alert_ref(spec: ReadonlyAlertSpec<'_>) -> String {
    let label = molten_preserves_core::view::FieldLabel;
    let value = molten_preserves_core::build::record("protected-rescue-readonly-alert-v1", vec![
        field_string(label("rescue-id"), spec.rescue_id),
        field_string(label("alert-code"), spec.alert_code),
        field_string(label("window"), spec.window_ref),
    ]);
    molten_preserves_core::build::canonical_hash(&value)
}
