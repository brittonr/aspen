//! Continuity GC-root hold coordination tests using canonical retention witnesses.

use molten_retention_core::continuity_holds::RetentionAuthorityVerifierPort;

use super::super::*;

struct TestWiredRetentionVerifier;

impl RetentionAuthorityVerifierPort for TestWiredRetentionVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        true
    }

    fn verify_retention_authority(
        &self,
        _claim: &molten_retention_core::continuity_holds::RetentionAuthorityClaim,
        _now_tick: u64,
    ) -> core::result::Result<(), molten_retention_core::continuity_holds::RetentionAuthorityError> {
        Ok(())
    }
}

fn retention_claim(
    action: molten_retention_core::continuity_holds::RetentionAuthorityAction,
    hold_name: &str,
    target_hold_ref: Option<molten_preserves_core::identity::ContentRef>,
) -> molten_retention_core::continuity_holds::RetentionAuthorityClaim {
    molten_retention_core::continuity_holds::RetentionAuthorityClaim {
        action,
        actor_ref: super::cref(super::REF_A),
        authority_grant_ref: super::cref(super::REF_B),
        target_hold_name: hold_name.to_owned(),
        target_hold_ref,
        policy_refs: vec![super::cref(super::REF_B)],
        evidence_refs: vec![super::cref(super::REF_C)],
        granted_at_tick: 1,
        expires_at_tick: 500,
    }
}

fn sample_hold_input(hold_name: &str) -> HostSnapshotHoldInput {
    HostSnapshotHoldInput {
        hold_name: hold_name.to_owned(),
        commit_ref: super::cref(super::REF_D),
        prolly_root_ref: super::cref(super::REF_E),
        prolly_subtree_refs: vec![],
        mantle_blob_refs: vec![
            molten_retention_core::continuity_holds::MantleCasBlobRef::parse(super::REF_F, None, 4096)
                .expect("blob ref"),
        ],
        retention_class: String::from("replay-snapshot"),
        owner_ref: super::cref(super::REF_A),
        policy_refs: vec![super::cref(super::REF_B)],
        expires_at_tick: 1_000,
    }
}

fn admit_release_witness(
    hold_name: &str,
    target_hold_ref: molten_preserves_core::identity::ContentRef,
    now_tick: u64,
) -> molten_retention_core::continuity_holds::VerifiedRetentionAuthorityWitness {
    let claim = retention_claim(
        molten_retention_core::continuity_holds::RetentionAuthorityAction::ReleaseHold,
        hold_name,
        Some(target_hold_ref),
    );
    molten_retention_core::continuity_holds::admit_retention_authority(&claim, &TestWiredRetentionVerifier, now_tick)
        .expect("release witness")
}

// r[verify molten.world_commit.continuity_snapshot_retention]
// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn host_gc_root_coordinator_uses_canonical_retention_witness_and_enforces_release() {
    let dir = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("cap tempdir");
    let mut coord = HostContinuityGcRootCoordinator::with_cap_dir(dir.open_dir(".").expect("open cap dir"));

    let hold_name = "workspace-continuity-snap-1";
    let register_claim = retention_claim(
        molten_retention_core::continuity_holds::RetentionAuthorityAction::RegisterHold,
        hold_name,
        None,
    );
    assert_eq!(
        molten_retention_core::continuity_holds::admit_retention_authority(
            &register_claim,
            &molten_retention_core::continuity_holds::UnwiredRetentionAuthorityVerifier,
            10
        ),
        Err(molten_retention_core::continuity_holds::RetentionAuthorityError::UnwiredAuthorityVerifier)
    );

    let reg_witness = molten_retention_core::continuity_holds::admit_retention_authority(
        &register_claim,
        &TestWiredRetentionVerifier,
        10,
    )
    .expect("canonical retention authority witness");
    let hold_input = sample_hold_input(hold_name);
    assert_eq!(coord.register_hold(None, &hold_input, 10), Err(HostGcHoldError::MissingAuthorityWitness));

    let reg = coord.register_hold(Some(reg_witness), &hold_input, 10).expect("register hold");
    assert!(dir.exists(CONTINUITY_GC_ROOT_MANIFEST_FILENAME));

    let sweep = coord.evaluate_sweep(&[
        super::cref(super::REF_D),
        super::cref(super::REF_F),
        super::cref(super::REF_B),
    ]);
    assert_eq!(sweep.protected_refs, vec![super::cref(super::REF_D), super::cref(super::REF_F)]);
    assert_eq!(sweep.sweep_eligible_refs, vec![super::cref(super::REF_B)]);

    let unauth_err = coord
        .release_hold(None, hold_name, reg.hold_ref.clone(), super::cref(super::REF_A), 20)
        .expect_err("unauthorized release must deny");
    assert!(matches!(
        unauth_err,
        HostGcHoldError::ReleaseDenied { ref reason, .. } if reason == "missing-retention-authority"
    ));
    assert!(coord.ledger().active_hold(hold_name).is_some());

    let stale_release_witness = admit_release_witness(hold_name, super::cref(super::REF_B), 25);
    let stale_err = coord
        .release_hold(Some(stale_release_witness), hold_name, super::cref(super::REF_B), super::cref(super::REF_A), 25)
        .expect_err("stale hold ref must deny");
    assert!(matches!(
        stale_err,
        HostGcHoldError::ReleaseDenied { ref reason, .. } if reason == "stale-hold-ref"
    ));

    let valid_release_witness = admit_release_witness(hold_name, reg.hold_ref.clone(), 30);
    let rel = coord
        .release_hold(Some(valid_release_witness), hold_name, reg.hold_ref, super::cref(super::REF_A), 30)
        .expect("authorized release succeeds");
    assert_eq!(rel.decision, "pass");
    assert!(coord.ledger().active_hold(hold_name).is_none());
}
