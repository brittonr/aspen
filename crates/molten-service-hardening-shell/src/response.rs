//! Imperative capability-gated eBPF auto-containment shell and redacted `ReplayComplete` forensic
//! capsule builder.
//!
//! Preserves Aspen's read-only eBPF observation boundary (`linux_ebpf_observability.boundary`):
//! OnixOS remains sole owner of BPF program loading and lifecycle; this shell exposes ZERO BPF
//! loader mutation methods and executes quarantine ONLY when the pure `#![no_std]` evaluator in
//! [`molten_service_fsm_core::auto_containment`] returns
//! [`ContainmentDecision::QuarantineAndRevoke`] under an active [`ContainmentAuthorityGrant`].

fn field_string(label: &str, value: &str) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::string(value)])
}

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

/// Execution report returned by [`AutoContainmentShell::process_observation`].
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

/// Capability-gated imperative auto-containment shell wired to read-only eBPF observations.
#[derive(Debug)]
pub struct AutoContainmentShell<Q, R, F> {
    quarantine_port: Q,
    revocation_port: R,
    forensic_port: F,
}

impl<Q, R, F> AutoContainmentShell<Q, R, F>
where
    Q: UnitQuarantinePort,
    R: RevocationBroadcastPort,
    F: ForensicCapsuleStorePort,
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
    ) -> Result<ContainmentExecutionReport, String> {
        let decision = molten_service_fsm_core::auto_containment::evaluate_ebpf_containment(
            policy,
            authority,
            observation,
            now_tick,
        )
        .map_err(|err| format!("eBPF auto-containment policy evaluation failed: {}", err.code()))?;

        match decision {
            molten_service_fsm_core::auto_containment::ContainmentDecision::NoActionBenign => {
                Ok(ContainmentExecutionReport::BenignNoAction)
            }
            molten_service_fsm_core::auto_containment::ContainmentDecision::ProtectedRescueExempt {
                rescue_id,
                critical_alert_code,
                allow_readonly_forensic_capture,
            } => {
                let readonly_forensic_ref = if allow_readonly_forensic_capture {
                    compute_readonly_alert_ref(rescue_id, critical_alert_code, &observation.window_ref)
                } else {
                    String::from("none")
                };
                Ok(ContainmentExecutionReport::ProtectedRescueExempt {
                    rescue_id,
                    critical_alert_code,
                    readonly_forensic_ref,
                    quarantine_executed: false,
                })
            }
            molten_service_fsm_core::auto_containment::ContainmentDecision::AuditOnlyDenial {
                reason,
                trigger_kind,
            } => Ok(ContainmentExecutionReport::AuditOnly {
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
    ) -> Result<ContainmentExecutionReport, String> {
        // Defense-in-depth: re-verify protected rescue invariant before touching quarantine port.
        if let Some(protected) =
            molten_service_fsm_core::auto_containment::match_verified_protected_rescue(policy, observation)
        {
            return Ok(ContainmentExecutionReport::ProtectedRescueExempt {
                rescue_id: protected.rescue_id,
                critical_alert_code: protected.critical_alert_code,
                readonly_forensic_ref: compute_readonly_alert_ref(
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

        Ok(ContainmentExecutionReport::QuarantinedAndCaptured(Box::new(QuarantinedAndCapturedReport {
            plan: *plan,
            quarantine_receipt,
            revocation_receipt,
            capsule,
            retention_hold,
        })))
    }
}

/// Build a redacted [`ReplayCompleteForensicCapsule`] strictly adhering to
/// `linux_ebpf_observability.confidentiality` (zero raw secrets, private keys, cmdline args, or
/// unapproved payload bytes).
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
pub fn build_redacted_forensic_capsule(
    plan: &molten_service_fsm_core::auto_containment::ContainmentActionPlan,
    observation: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
    revocation_receipt: &RevocationBroadcastReceipt,
) -> Result<ReplayCompleteForensicCapsule, String> {
    let redacted_unit_name = sanitize_identifier(&plan.target_unit)?;
    let redacted_cgroup_class = sanitize_identifier(&plan.target_cgroup)?;
    let replay_boundary_val = molten_preserves_core::build::record("forensic-replay-boundary-v1", vec![
        molten_preserves_core::build::string(REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        field_string("window", &observation.window_ref),
        field_string("plan", &plan.plan_ref),
        field_string("revocation", &revocation_receipt.revocation_receipt_ref),
    ]);
    let replay_boundary_ref = molten_preserves_core::build::canonical_hash(&replay_boundary_val);
    let capsule_val = molten_preserves_core::build::record("replay-complete-forensic-capsule-v1", vec![
        molten_preserves_core::build::string(REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        field_string("window", &observation.window_ref),
        field_string("plan", &plan.plan_ref),
        field_string("unit", &redacted_unit_name),
        field_string("cgroup", &redacted_cgroup_class),
        field_string("trigger", plan.trigger_kind.as_str()),
        field_string("revocation", &revocation_receipt.revocation_receipt_ref),
        field_string("replay-boundary", &replay_boundary_ref),
    ]);
    let capsule_ref = molten_preserves_core::build::canonical_hash(&capsule_val);

    Ok(ReplayCompleteForensicCapsule {
        schema: REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA.to_owned(),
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
        confidentiality_contract_ref: EBPF_CONFIDENTIALITY_CONTRACT_REF.to_owned(),
        is_retention_hold_pinned: true,
        contains_raw_secrets_or_cmdline: false,
    })
}

fn sanitize_identifier(raw: &str) -> Result<String, String> {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("begin private key")
        || lower.contains("password=")
        || lower.contains("secret=")
        || lower.contains("token=")
        || lower.contains("bearer ")
    {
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

fn compute_readonly_alert_ref(rescue_id: &str, alert_code: &str, window_ref: &str) -> String {
    let value = molten_preserves_core::build::record("protected-rescue-readonly-alert-v1", vec![
        field_string("rescue-id", rescue_id),
        field_string("alert-code", alert_code),
        field_string("window", window_ref),
    ]);
    molten_preserves_core::build::canonical_hash(&value)
}

#[cfg(test)]
mod tests {

    use super::*;

    const POLICY_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    const AUTH_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
    const WINDOW_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
    const RESCUE_DIGEST: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
    const APP_DIGEST: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
    const TAMPERED_DIGEST: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

    #[derive(Default)]
    struct SpyQuarantinePort {
        quarantined_units: Vec<String>,
        mutate_bpf_loader: bool,
    }

    impl UnitQuarantinePort for SpyQuarantinePort {
        fn quarantine_unit(
            &mut self,
            unit_name: &str,
            cgroup_path: &str,
            authority_ref: &str,
        ) -> Result<UnitQuarantineReceipt, String> {
            self.quarantined_units.push(unit_name.to_owned());
            Ok(UnitQuarantineReceipt {
                unit_name: unit_name.to_owned(),
                cgroup_path: cgroup_path.to_owned(),
                authority_ref: authority_ref.to_owned(),
                is_frozen_and_network_isolated: true,
                mutated_bpf_loader_state: self.mutate_bpf_loader,
                quarantine_receipt_ref: WINDOW_REF.to_owned(),
            })
        }
    }

    struct SpyRevocationPort {
        broadcasts: u64,
        propagation_ms: u64,
    }

    impl RevocationBroadcastPort for SpyRevocationPort {
        fn broadcast_revocation(
            &mut self,
            plan: &molten_service_fsm_core::auto_containment::ContainmentActionPlan,
        ) -> Result<RevocationBroadcastReceipt, String> {
            self.broadcasts = self.broadcasts.saturating_add(1);
            Ok(RevocationBroadcastReceipt {
                plan_ref: plan.plan_ref.clone(),
                revoked_lease_count: plan.revoke_lease_refs.len() as u64,
                revoked_session_count: plan.revoke_session_refs.len() as u64,
                fenced_stream_count: plan.fence_stream_refs.len() as u64,
                retracted_assertion_count: plan.retract_assertion_refs.len() as u64,
                observed_propagation_ms: self.propagation_ms,
                revocation_receipt_ref: AUTH_REF.to_owned(),
            })
        }
    }

    #[derive(Default)]
    struct SpyForensicStore {
        pinned_capsules: Vec<ReplayCompleteForensicCapsule>,
    }

    impl ForensicCapsuleStorePort for SpyForensicStore {
        fn persist_and_pin_capsule(
            &mut self,
            capsule: &ReplayCompleteForensicCapsule,
        ) -> Result<ForensicRetentionHoldReceipt, String> {
            self.pinned_capsules.push(capsule.clone());
            Ok(ForensicRetentionHoldReceipt {
                capsule_ref: capsule.capsule_ref.clone(),
                retention_hold_ref: POLICY_REF.to_owned(),
                is_pinned: true,
            })
        }
    }

    fn sample_policy() -> molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy {
        let pins = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST
            .iter()
            .map(|entry| molten_service_fsm_core::auto_containment::PinnedRescueBinaryDigest {
                rescue_id: entry.rescue_id.to_owned(),
                immutable_store_path: format!(
                    "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                    entry.rescue_id, entry.required_store_binary_suffix
                ),
                binary_digest_ref: RESCUE_DIGEST.to_owned(),
            })
            .collect();
        molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update(
            &molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate {
                policy_ref: POLICY_REF.to_owned(),
                policy_authority_ref: AUTH_REF.to_owned(),
                is_enabled: true,
                is_override_builtin_rescue_requested: false,
                requested_allowlist_removals: Vec::new(),
                pinned_rescue_digests: pins,
                allow_mantle_store_prefix: true,
                revocation_slo_ms: 100,
            },
        )
        .expect("policy admits")
    }

    fn valid_authority() -> molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
        molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
            authority_ref: AUTH_REF.to_owned(),
            is_explicit_containment_authority: true,
            forbids_bpf_loader_mutation: true,
            granted_at_tick: 10,
            expires_at_tick: 500,
        }
    }

    // r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
    #[test]
    fn shell_quarantines_non_store_execve_revokes_capabilities_and_pins_redacted_capsule() {
        let policy = sample_policy();
        let auth = valid_authority();
        let mut shell = AutoContainmentShell::new(
            SpyQuarantinePort::default(),
            SpyRevocationPort {
                broadcasts: 0,
                propagation_ms: 18,
            },
            SpyForensicStore::default(),
        );

        let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
            window_ref: WINDOW_REF.to_owned(),
            window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
            observed_at_tick: 100,
            unit_name: "compromised-worker.service".to_owned(),
            cgroup_path: "system.slice/compromised-worker.service".to_owned(),
            spoofable_comm: "secret=SUPERSECRET_DO_NOT_LEAK".to_owned(),
            executable_path: "/dev/shm/payload --token=LEAK_ME".to_owned(),
            expected_binary_digest_ref: Some(APP_DIGEST.to_owned()),
            observed_binary_digest_ref: Some(TAMPERED_DIGEST.to_owned()),
            is_anomaly_flagged: true,
            active_lease_refs: vec!["lease-a".to_owned(), "lease-b".to_owned()],
            active_session_refs: vec!["unix-sess-1".to_owned()],
            active_stream_refs: vec!["iroh-stream-1".to_owned()],
            active_assertion_refs: vec!["ds-assert-1".to_owned()],
        };

        let report = shell.process_observation(&policy, Some(&auth), &obs, 100).expect("quarantine executes");
        match report {
            ContainmentExecutionReport::QuarantinedAndCaptured(captured) => {
                let QuarantinedAndCapturedReport {
                    revocation_receipt,
                    capsule,
                    retention_hold,
                    ..
                } = *captured;
                assert_eq!(revocation_receipt.revoked_lease_count, 2);
                assert_eq!(revocation_receipt.fenced_stream_count, 1);
                assert_eq!(revocation_receipt.retracted_assertion_count, 1);
                assert!(revocation_receipt.observed_propagation_ms <= 100);
                assert!(retention_hold.is_pinned);
                assert!(!capsule.contains_raw_secrets_or_cmdline);
                // Confidentiality guarantee: capsule debug/fields contain ZERO secret/cmdline bytes!
                let rendered = format!("{capsule:?}");
                assert!(!rendered.contains("SUPERSECRET_DO_NOT_LEAK"));
                assert!(!rendered.contains("LEAK_ME"));
                assert!(!rendered.contains("/dev/shm/payload"));
            }
            other => panic!("expected QuarantinedAndCaptured, got {other:?}"),
        }
        assert_eq!(shell.quarantine_port().quarantined_units, vec!["compromised-worker.service"]);
        assert_eq!(shell.revocation_port().broadcasts, 1);
        assert_eq!(shell.forensic_port().pinned_capsules.len(), 1);
    }

    // r[verify linux_ebpf_observability.protected_rescue_allowlist]
    #[test]
    fn shell_never_quarantines_or_revokes_verified_rescue_or_console_or_break_glass_units() {
        let policy = sample_policy();
        let auth = valid_authority();
        let mut shell = AutoContainmentShell::new(
            SpyQuarantinePort::default(),
            SpyRevocationPort {
                broadcasts: 0,
                propagation_ms: 10,
            },
            SpyForensicStore::default(),
        );

        let protected_cases = [
            (
                "onixos-rescue-iroh.service",
                "system.slice/onixos-rescue-iroh.service",
                "/nix/store/0123456789abcdef0123456789abcdef-onixos-rescue-iroh/bin/onixos-rescue-iroh",
            ),
            (
                "serial-getty@ttyS0.service",
                "system.slice/system-serial\\x2dgetty.slice/serial-getty@ttyS0.service",
                "/nix/store/0123456789abcdef0123456789abcdef-local-serial-getty/sbin/agetty",
            ),
            (
                "getty@tty1.service",
                "system.slice/system-getty.slice/getty@tty1.service",
                "/nix/store/0123456789abcdef0123456789abcdef-local-tty-getty/sbin/agetty",
            ),
            (
                "aspen-break-glass-recovery.service",
                "system.slice/aspen-break-glass-recovery.service",
                "/nix/store/0123456789abcdef0123456789abcdef-aspen-break-glass-recovery/bin/aspen-break-glass-recovery",
            ),
        ];

        for (unit, cgroup, path) in protected_cases {
            let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
                window_ref: WINDOW_REF.to_owned(),
                window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
                observed_at_tick: 120,
                unit_name: unit.to_owned(),
                cgroup_path: cgroup.to_owned(),
                spoofable_comm: unit.to_owned(),
                executable_path: path.to_owned(),
                expected_binary_digest_ref: Some(RESCUE_DIGEST.to_owned()),
                observed_binary_digest_ref: Some(RESCUE_DIGEST.to_owned()),
                is_anomaly_flagged: true,
                active_lease_refs: vec!["rescue-cap".to_owned()],
                active_session_refs: vec!["rescue-sess".to_owned()],
                active_stream_refs: vec!["rescue-stream".to_owned()],
                active_assertion_refs: vec!["rescue-assert".to_owned()],
            };
            let report = shell
                .process_observation(&policy, Some(&auth), &obs, 120)
                .expect("protected rescue evaluates cleanly");
            assert!(matches!(report, ContainmentExecutionReport::ProtectedRescueExempt {
                quarantine_executed: false,
                ..
            }));
        }

        // ZERO quarantine calls and ZERO revocation broadcasts executed against protected rescue!
        assert!(shell.quarantine_port().quarantined_units.is_empty());
        assert_eq!(shell.revocation_port().broadcasts, 0);
    }

    // r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
    // r[verify linux_ebpf_observability.protected_rescue_allowlist]
    #[test]
    fn shell_rejects_bpf_loader_mutation_missing_authority_and_adversarial_policy_removal() {
        let policy = sample_policy();
        let auth = valid_authority();

        let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
            window_ref: WINDOW_REF.to_owned(),
            window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
            observed_at_tick: 150,
            unit_name: "app-worker.service".to_owned(),
            cgroup_path: "system.slice/app-worker.service".to_owned(),
            spoofable_comm: "onixos-rescue-iroh".to_owned(), // Spoofed comm!
            executable_path: "/tmp/onixos-rescue-iroh".to_owned(), // Mutable spoofed path!
            expected_binary_digest_ref: Some(APP_DIGEST.to_owned()),
            observed_binary_digest_ref: Some(TAMPERED_DIGEST.to_owned()),
            is_anomaly_flagged: true,
            active_lease_refs: vec!["lease-1".to_owned()],
            active_session_refs: Vec::new(),
            active_stream_refs: Vec::new(),
            active_assertion_refs: Vec::new(),
        };

        // 1. Missing authority -> AuditOnly, zero quarantine calls.
        let mut unauth_shell = AutoContainmentShell::new(
            SpyQuarantinePort::default(),
            SpyRevocationPort {
                broadcasts: 0,
                propagation_ms: 12,
            },
            SpyForensicStore::default(),
        );
        let unauth_report = unauth_shell.process_observation(&policy, None, &obs, 150).expect("audit only succeeds");
        assert!(matches!(unauth_report, ContainmentExecutionReport::AuditOnly {
            reason: molten_service_fsm_core::auto_containment::ContainmentAuditReason::MissingContainmentAuthority,
            quarantine_executed: false,
            ..
        }));
        assert!(unauth_shell.quarantine_port().quarantined_units.is_empty());

        // 2. Quarantine port claiming BPF loader mutation MUST fail closed!
        let mut bpf_mutating_shell = AutoContainmentShell::new(
            SpyQuarantinePort {
                quarantined_units: Vec::new(),
                mutate_bpf_loader: true,
            },
            SpyRevocationPort {
                broadcasts: 0,
                propagation_ms: 12,
            },
            SpyForensicStore::default(),
        );
        let bpf_err = bpf_mutating_shell
            .process_observation(&policy, Some(&auth), &obs, 150)
            .expect_err("BPF loader mutation must fail closed");
        assert!(bpf_err.contains("read-only eBPF boundary"), "unexpected error: {bpf_err}");

        // 3. Adversarial policy reload trying to remove serial-getty@ or wildcard `*` MUST deny!
        let adversarial = molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate {
            policy_ref: POLICY_REF.to_owned(),
            policy_authority_ref: AUTH_REF.to_owned(),
            is_enabled: true,
            is_override_builtin_rescue_requested: false,
            requested_allowlist_removals: vec!["*".to_owned()],
            pinned_rescue_digests: policy.pinned_rescue_digests().to_vec(),
            allow_mantle_store_prefix: true,
            revocation_slo_ms: 100,
        };
        assert_eq!(
            molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update(&adversarial),
            Err(molten_service_fsm_core::auto_containment::ContainmentPolicyError::ProtectedRescueInvariantViolation)
        );
    }
}
