use molten_retention_core::continuity_holds::RetentionAuthorityVerifierPort;

pub(super) const REF_POLICY: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const REF_AUTH: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
pub(super) const REF_WINDOW: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
pub(super) const REF_RESCUE_BIN: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
pub(super) const REF_EXPECTED_BIN: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
pub(super) const REF_TAMPERED_BIN: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";
pub(super) const REF_EVIDENCE: &str = "blake3:7777777777777777777777777777777777777777777777777777777777777777";
pub(super) const REF_OWNER: &str = "blake3:8888888888888888888888888888888888888888888888888888888888888888";

pub(super) struct TestRetentionVerifier;

impl RetentionAuthorityVerifierPort for TestRetentionVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        true
    }

    fn verify_retention_authority(
        &self,
        _claim: &molten_retention_core::continuity_holds::HoldAuthorityClaim,
        _now_tick: u64,
    ) -> core::result::Result<(), molten_retention_core::continuity_holds::HoldAuthorityError> {
        Ok(())
    }
}

pub(super) fn sample_policy()
-> core::result::Result<molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy, String> {
    let pins: Vec<_> = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| molten_service_fsm_core::auto_containment::PinnedRescueBinaryDigest {
            rescue_id: entry.rescue_id.to_owned(),
            immutable_store_path: format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id, entry.required_store_binary_suffix
            ),
            binary_digest_ref: REF_RESCUE_BIN.to_owned(),
        })
        .collect();
    assert!(!pins.is_empty());
    assert_eq!(pins.len(), molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST.len());
    molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update(
        &molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate {
            policy_ref: REF_POLICY.to_owned(),
            policy_authority_ref: REF_AUTH.to_owned(),
            is_enabled: true,
            is_override_builtin_rescue_requested: false,
            requested_allowlist_removals: Vec::new(),
            pinned_rescue_digests: pins,
            allow_mantle_store_prefix: true,
            revocation_slo_ms: 100,
        },
    )
    .map_err(|err| format!("policy admits: {err:?}"))
}

pub(super) fn valid_grant() -> molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
    molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
        authority_ref: REF_AUTH.to_owned(),
        is_explicit_containment_authority: true,
        forbids_bpf_loader_mutation: true,
        granted_at_tick: 1,
        expires_at_tick: 1_000,
    }
}

pub(super) fn evaluate_plan(
    policy: &molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy,
    obs: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
) -> core::result::Result<molten_service_fsm_core::auto_containment::ContainmentActionPlan, String> {
    let decision =
        molten_service_fsm_core::auto_containment::evaluate_ebpf_containment(policy, Some(&valid_grant()), obs, 100)
            .map_err(|err| format!("eval: {err:?}"))?;
    match decision {
        molten_service_fsm_core::auto_containment::ContainmentDecision::QuarantineAndRevoke(plan) => Ok(*plan),
        other => Err(format!("expected QuarantineAndRevoke, got {other:?}")),
    }
}

pub(super) fn seal_default(
    policy: &molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy,
    observation: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
    plan: &molten_service_fsm_core::auto_containment::ContainmentActionPlan,
    observed_revocation_ms: u64,
) -> Result<
    molten_world_replay::forensic_capsule::SealedEvidenceBundle,
    molten_world_replay::forensic_capsule::EvidenceBundleError,
> {
    molten_world_replay::forensic_capsule::package_redacted_evidence_bundle(
        &molten_world_replay::forensic_capsule::EvidenceBundleSealInput {
            policy,
            observation,
            plan,
            revocation_receipt_ref: REF_EVIDENCE,
            observed_revocation_ms,
            mutated_bpf_loader_state: false,
        },
    )
}

pub(super) fn rogue_attack_observation() -> molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
    molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("rogue-workload.service"),
        cgroup_path: String::from("system.slice/rogue-workload.service"),
        spoofable_comm: String::from("BEGIN PRIVATE KEY"),
        executable_path: String::from("/tmp/dropper --password=SUPER_SECRET_VALUE"),
        expected_binary_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-rogue-1")],
        active_session_refs: vec![String::from("sess-1")],
        active_stream_refs: vec![String::from("iroh-stream-99")],
        active_assertion_refs: vec![String::from("ds-assert-77")],
    }
}

pub(super) fn assert_pinned_and_roundtrips(
    sealed: &molten_world_replay::forensic_capsule::SealedEvidenceBundle,
) -> core::result::Result<(), String> {
    let mut ledger = molten_retention_core::continuity_holds::ContinuityHoldLedger::new();
    let hold_name = molten_world_replay::forensic_capsule::evidence_bundle_hold_name(&sealed.capsule_ref);
    let witness = mint_register_hold_witness(hold_name)?;
    let pin = molten_world_replay::forensic_capsule::retain_evidence_bundle_in_ledger(
        &mut ledger,
        sealed,
        molten_world_replay::forensic_capsule::EvidenceBundlePinInput {
            authority_witness: witness,
            policy_refs: vec![REF_POLICY.to_owned()],
            now_tick: 100,
            hold_ttl_ticks: 3_600,
        },
    )
    .map_err(|err| format!("pin forensic capsule in ledger: {err}"))?;
    assert!(pin.is_pinned);

    let decoded_val = molten_preserves_shell::parse_canonical_bytes(&sealed.canonical_bytes)
        .map_err(|err| format!("parse canonical bytes: {err}"))?;
    let verified = molten_world_replay::forensic_capsule::check_evidence_bundle_value(&decoded_val)
        .map_err(|err| format!("verify forensic capsule: {err}"))?;
    assert_eq!(verified.capsule_ref, sealed.capsule_ref);
    assert_eq!(verified.replay_boundary_ref, sealed.replay_boundary_ref);

    let cap_cref = parse_blob(sealed.capsule_ref.as_str())?.blob_ref;
    let other_cref = parse_blob(REF_TAMPERED_BIN)?.blob_ref;
    let sweep = ledger.evaluate_sweep_candidates(&[cap_cref.clone(), other_cref.clone()]);
    assert_eq!(sweep.protected_refs, vec![cap_cref]);
    assert_eq!(sweep.sweep_eligible_refs, vec![other_cref]);
    Ok(())
}

fn parse_blob(raw: &str) -> core::result::Result<molten_retention_core::continuity_holds::MantleCasBlobRef, String> {
    molten_retention_core::continuity_holds::MantleCasBlobRef::parse(raw, None, 0)
        .map_err(|err| format!("parse blob ref `{raw}`: {err}"))
}

fn mint_register_hold_witness(
    hold_name: String,
) -> core::result::Result<molten_retention_core::continuity_holds::VerifiedRetentionAuthorityWitness, String> {
    let owner_ref = parse_blob(REF_OWNER)?.blob_ref;
    let auth_grant_ref = parse_blob(REF_AUTH)?.blob_ref;
    let policy_ref = parse_blob(REF_POLICY)?.blob_ref;
    let evidence_ref = parse_blob(REF_EVIDENCE)?.blob_ref;
    assert!(!hold_name.is_empty());
    let witness = molten_retention_core::continuity_holds::admit_hold_authority(
        &molten_retention_core::continuity_holds::HoldAuthorityClaim {
            action: molten_retention_core::continuity_holds::HoldAuthorityAction::RegisterHold,
            actor_ref: owner_ref,
            authority_grant_ref: auth_grant_ref,
            target_hold_name: hold_name,
            target_hold_ref: None,
            policy_refs: vec![policy_ref],
            evidence_refs: vec![evidence_ref],
            granted_at_tick: 1,
            expires_at_tick: 5_000,
        },
        &TestRetentionVerifier,
        100,
    )
    .map_err(|err| format!("retention authority witness: {err}"))?;
    assert!(!witness.evidence_refs().is_empty());
    Ok(witness)
}

pub(super) fn assert_spoofed_getty_does_not_evade(
    policy: &molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy,
) -> core::result::Result<(), String> {
    let evader = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("getty@tty9.service"),
        cgroup_path: String::from("user.slice/user-1000.slice/getty@tty9.service"),
        spoofable_comm: String::from("agetty"),
        executable_path: String::from("/tmp/evil-agetty"),
        expected_binary_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-evader-1")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };
    let evader_plan = evaluate_plan(policy, &evader)?;
    let evader_capsule = seal_default(policy, &evader, &evader_plan, 8)
        .map_err(|err| format!("spoofed getty@tty9 unit MUST NOT evade forensic capture: {err}"))?;
    assert_eq!(evader_capsule.redacted_unit_name, "getty@tty9.service");
    assert!(!evader_capsule.contains_raw_secrets_or_cmdline);
    Ok(())
}
