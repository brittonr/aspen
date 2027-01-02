use super::*;

fn cref(ch: char) -> molten_preserves_core::identity::ContentRef {
    let hex: String = core::iter::repeat_n(ch, 64).collect();
    molten_preserves_core::identity::ContentRef::from_hex(&hex).expect("valid hex ref")
}

struct TestHoldAuthorityVerifier {
    allowed_grant: molten_preserves_core::identity::ContentRef,
}

impl RetentionAuthorityVerifierPort for TestHoldAuthorityVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        true
    }

    fn verify_retention_authority(
        &self,
        claim: &HoldAuthorityClaim,
        _now_tick: u64,
    ) -> core::result::Result<(), HoldAuthorityError> {
        if claim.authority_grant_ref == self.allowed_grant {
            Ok(())
        } else {
            Err(HoldAuthorityError::VerifierDenied("untrusted retention authority grant".to_string()))
        }
    }
}

fn test_verifier() -> TestHoldAuthorityVerifier {
    TestHoldAuthorityVerifier {
        allowed_grant: cref('7'),
    }
}

fn mint_register_witness(
    hold_name: &str,
    owner: molten_preserves_core::identity::ContentRef,
    now_tick: u64,
) -> VerifiedRetentionAuthorityWitness {
    let claim = HoldAuthorityClaim {
        action: HoldAuthorityAction::RegisterHold,
        actor_ref: owner,
        authority_grant_ref: cref('7'),
        target_hold_name: hold_name.to_string(),
        target_hold_ref: None,
        policy_refs: vec![cref('c')],
        evidence_refs: vec![cref('d')],
        granted_at_tick: now_tick,
        expires_at_tick: now_tick.saturating_add(500),
    };
    admit_hold_authority(&claim, &test_verifier(), now_tick).expect("mint register witness")
}

struct ReleaseWindow {
    granted_at_tick: u64,
    expires_at_tick: u64,
    now_tick: u64,
}

struct HoldWindow {
    expires_at_tick: u64,
    now_tick: u64,
}

fn mint_release_witness(
    hold_name: &str,
    hold_ref: molten_preserves_core::identity::ContentRef,
    requester: molten_preserves_core::identity::ContentRef,
    window: ReleaseWindow,
) -> VerifiedRetentionAuthorityWitness {
    let claim = HoldAuthorityClaim {
        action: HoldAuthorityAction::ReleaseHold,
        actor_ref: requester,
        authority_grant_ref: cref('7'),
        target_hold_name: hold_name.to_string(),
        target_hold_ref: Some(hold_ref),
        policy_refs: vec![cref('c')],
        evidence_refs: vec![cref('d')],
        granted_at_tick: window.granted_at_tick,
        expires_at_tick: window.expires_at_tick,
    };
    admit_hold_authority(&claim, &test_verifier(), window.now_tick).expect("mint release witness")
}

fn hold_request(name: &str, blob_char: char, window: HoldWindow) -> ContinuitySnapshotHoldRequest {
    debug_assert!(!name.is_empty());
    debug_assert!(window.expires_at_tick > window.now_tick);
    let owner = cref('a');
    ContinuitySnapshotHoldRequest {
        hold_name: name.to_string(),
        commit_ref: cref('1'),
        prolly_root_ref: cref('2'),
        prolly_subtree_refs: vec![cref('3'), cref('4')],
        mantle_blob_refs: vec![MantleCasBlobRef {
            blob_ref: cref(blob_char),
            bao_outboard_ref: Some(cref('b')),
            byte_len: 4_096,
        }],
        retention_class: crate::vocab::CLASS_REPLAY_SNAPSHOT.to_string(),
        owner_ref: owner.clone(),
        policy_refs: vec![cref('c')],
        evidence_refs: vec![cref('d')],
        expires_at_tick: window.expires_at_tick,
        authority_witness: mint_register_witness(name, owner, window.now_tick),
    }
}

// r[verify molten.world_commit.continuity_snapshot_retention]
// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn active_continuity_hold_pins_mantle_cas_closure_against_host_gc() {
    let mut ledger = ContinuityHoldLedger::new();
    let req = hold_request("workspace.alice.snap1", '5', HoldWindow {
        expires_at_tick: 1_000,
        now_tick: 100,
    });
    let reg = ledger.register_hold(&req, 100).expect("register hold");
    assert_eq!(reg.hold_name, "workspace.alice.snap1");
    assert!(reg.receipt_ref.as_str().starts_with("blake3:"));

    let manifest = ledger.gc_root_manifest();
    assert!(manifest.protected_commit_refs.contains(&cref('1')));
    assert!(manifest.protected_prolly_refs.contains(&cref('2')));
    assert!(manifest.protected_prolly_refs.contains(&cref('3')));
    assert!(manifest.protected_mantle_blob_refs.contains(&cref('5')));
    assert!(manifest.protected_mantle_blob_refs.contains(&cref('b')));

    let unreferenced = cref('f');
    let report = ledger.evaluate_sweep_candidates(&[
        cref('1'),
        cref('2'),
        cref('3'),
        cref('5'),
        cref('b'),
        unreferenced.clone(),
    ]);
    assert_eq!(report.sweep_eligible_refs, vec![unreferenced]);
    assert_eq!(report.protected_refs.len(), 5);
}

fn release_request(
    hold_ref: molten_preserves_core::identity::ContentRef,
    authority_witness: Option<VerifiedRetentionAuthorityWitness>,
) -> ContinuityHoldReleaseRequest {
    ContinuityHoldReleaseRequest {
        hold_name: "workspace.alice.snap1".to_string(),
        hold_ref,
        requester_ref: cref('e'),
        authority_evidence_refs: vec![cref('d')],
        authority_witness,
    }
}

fn assert_denied_release(
    ledger: &mut ContinuityHoldLedger,
    request: &ContinuityHoldReleaseRequest,
    now_tick: u64,
    expected_reason: &str,
) {
    let manifest_before = ledger.gc_root_manifest();
    let denied = ledger.release_hold(request, now_tick).expect_err("release must deny");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.release_reason, expected_reason);
    assert_eq!(ledger.gc_root_manifest(), manifest_before);
}

// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn unauthorized_or_stale_hold_release_denies_and_preserves_gc_root_pins() {
    let mut ledger = ContinuityHoldLedger::new();
    let reg = ledger
        .register_hold(
            &hold_request("workspace.alice.snap1", '5', HoldWindow {
                expires_at_tick: 1_000,
                now_tick: 100,
            }),
            100,
        )
        .expect("register");

    // 0. Unwired authority verifier MUST refuse to mint a witness fail-closed!
    let unwired_claim = HoldAuthorityClaim {
        action: HoldAuthorityAction::ReleaseHold,
        actor_ref: cref('e'),
        authority_grant_ref: cref('7'),
        target_hold_name: "workspace.alice.snap1".to_string(),
        target_hold_ref: Some(reg.hold_ref.clone()),
        policy_refs: vec![cref('c')],
        evidence_refs: vec![cref('d')],
        granted_at_tick: 120,
        expires_at_tick: 300,
    };
    assert_eq!(
        admit_hold_authority(&unwired_claim, &UnwiredHoldAuthorityVerifier, 120),
        Err(HoldAuthorityError::UnwiredAuthorityVerifier)
    );

    // 1. Missing authority witness (`None`) denies fail-closed and preserves pins.
    assert_denied_release(
        &mut ledger,
        &release_request(reg.hold_ref.clone(), None),
        120,
        "missing-retention-authority",
    );

    // 2. Wrong-action witness (RegisterHold reused for ReleaseHold) denies fail-closed.
    let wrong_action_witness = mint_register_witness("workspace.alice.snap1", cref('e'), 120);
    assert_denied_release(
        &mut ledger,
        &release_request(reg.hold_ref.clone(), Some(wrong_action_witness)),
        125,
        "invalid-retention-authority-action",
    );

    // 3. Stale hold_ref denies fail-closed and preserves pins.
    let stale_witness = mint_release_witness("workspace.alice.snap1", cref('9'), cref('e'), ReleaseWindow {
        granted_at_tick: 120,
        expires_at_tick: 400,
        now_tick: 130,
    });
    assert_denied_release(&mut ledger, &release_request(cref('9'), Some(stale_witness)), 130, "stale-hold-ref");

    // 4. Witness bound to a different hold_ref or expired denies fail-closed.
    let expired_witness =
        mint_release_witness("workspace.alice.snap1", reg.hold_ref.clone(), cref('e'), ReleaseWindow {
            granted_at_tick: 120,
            expires_at_tick: 135,
            now_tick: 130,
        });
    assert_denied_release(
        &mut ledger,
        &release_request(reg.hold_ref.clone(), Some(expired_witness)),
        135,
        "expired-retention-authority-witness",
    );

    // 5. Valid authority witness + exact hold_ref releases and makes blob sweep-eligible.
    let valid_witness = mint_release_witness("workspace.alice.snap1", reg.hold_ref.clone(), cref('e'), ReleaseWindow {
        granted_at_tick: 135,
        expires_at_tick: 500,
        now_tick: 140,
    });
    let released = ledger
        .release_hold(&release_request(reg.hold_ref, Some(valid_witness)), 140)
        .expect("authorized release succeeds");
    assert_eq!(released.decision, "pass");
    assert_eq!(ledger.evaluate_sweep_candidates(&[cref('5')]).sweep_eligible_refs, vec![cref('5')]);
}

// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn bounded_ttl_prevents_unbounded_gc_root_leakage_and_rejects_raw_paths() {
    assert!(matches!(
        MantleCasBlobRef::parse("/var/lib/aspen/blob.bin", None, 64),
        Err(crate::failure::KernelError::InvalidHarness(ref msg)) if msg.contains("invalid Mantle CAS blob ref")
    ));
    assert!(matches!(
        MantleCasBlobRef::parse("blake3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", None, 64),
        Err(crate::failure::KernelError::InvalidHarness(ref msg)) if msg.contains("invalid Mantle CAS blob ref")
    ));

    let mut ledger = ContinuityHoldLedger::new();
    let over_ttl = hold_request("too.long", '5', HoldWindow {
        expires_at_tick: 100 + MAX_CONTINUITY_HOLD_TTL_TICKS + 1,
        now_tick: 100,
    });
    assert!(matches!(
        ledger.register_hold(&over_ttl, 100),
        Err(crate::failure::KernelError::InvalidHarness(ref msg)) if msg.contains("exceeds maximum bounded hold horizon")
    ));

    // Registering with a witness minted for a different hold name MUST fail closed.
    let mut mismatched = hold_request("bounded.hold", '5', HoldWindow {
        expires_at_tick: 500,
        now_tick: 100,
    });
    mismatched.authority_witness = mint_register_witness("other.hold", cref('a'), 100);
    assert!(matches!(
        ledger.register_hold(&mismatched, 100),
        Err(crate::failure::KernelError::InvalidHarness(ref msg)) if msg.contains("does not match hold_name or owner_ref")
    ));

    ledger
        .register_hold(
            &hold_request("bounded.hold", '5', HoldWindow {
                expires_at_tick: 500,
                now_tick: 100,
            }),
            100,
        )
        .expect("bounded hold registers");
    let expired = ledger.expire_holds(500).expect("expire at tick 500");
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].release_reason, "ttl-expired");
    assert_eq!(ledger.evaluate_sweep_candidates(&[cref('5')]).sweep_eligible_refs, vec![cref('5')]);
}
