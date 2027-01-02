//! The deterministic retention fixture: a class profile, a pin, a denied delete, an unpin, and a
//! tombstoning delete, written as bundle members.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

const OBJECT_KIND: &str = "encrypted-ref";
const MAX_ARTIFACTS: u64 = molten_retention_core::vocab::MAX_REFS;

struct SeedRefs {
    object_ref: String,
    owner_ref: String,
    policy_refs: Vec<String>,
    evidence_refs: Vec<String>,
}

fn seed_refs() -> SeedRefs {
    SeedRefs {
        object_ref: molten_retention_core::guard::synthetic_ref("retention-object"),
        owner_ref: molten_retention_core::guard::synthetic_ref("owner"),
        policy_refs: vec![molten_retention_core::guard::synthetic_ref("policy")],
        evidence_refs: vec![molten_retention_core::guard::synthetic_ref("evidence")],
    }
}

/// Runs the fixture into `out` and returns each member's file name and value.
pub fn run_fixture(out: &std::path::Path) -> crate::failures::Result<Vec<(String, preserves::IOValue)>> {
    let output_root = crate::local_store::ArtifactStoreRoot::open(out)?;
    let root = super::CapabilityRetentionRoot::open_bundle_state(&output_root)?;
    super::stockroom::ensure_store(&root)?;
    let seed = seed_refs();
    let class = class_value(&seed)?;
    let pin = super::entry::holding::pin_object_with_root(&root, pin_input(&seed))?;
    let deny = evaluation(&root, &seed, molten_retention_core::vocab::ACTION_DELETE)?;
    let unpin = super::entry::holding::unpin_object_with_root(super::entry::holding::UnpinObjectInput {
        root: &root,
        pin_ref: &pin.pin.pin_ref,
        requester_ref: &seed.owner_ref,
        policy_refs: &seed.policy_refs,
        evidence_refs: &seed.evidence_refs,
        has_authority: true,
    })?;
    let delete = evaluation(&root, &seed, molten_retention_core::vocab::ACTION_TOMBSTONE)?;
    let mut members = vec![
        ("retention-class.preserves".to_string(), class),
        ("pin.preserves".to_string(), pin.pin.value),
        ("pin-receipt.preserves".to_string(), pin.receipt.value),
        ("delete-denied.preserves".to_string(), deny.receipt.value),
        ("unpin-receipt.preserves".to_string(), unpin.value),
        ("tombstone-receipt.preserves".to_string(), delete.receipt.value),
    ];
    if let Some(tombstone) = delete.tombstone {
        members.push(("tombstone.preserves".to_string(), tombstone.value));
    }
    let mut artifacts = Vec::new();
    for (name, value) in members {
        let value = super::bridge::io(&value)?;
        molten_retention_core::guard::push_bounded(
            &mut artifacts,
            (name, value),
            MAX_ARTIFACTS,
            "retention fixture artifacts",
        )?;
    }
    for (name, value) in &artifacts {
        super::parcel::write_member(&output_root, name, crate::codec::to_text(value)?)?;
    }
    debug_assert!(!artifacts.is_empty());
    debug_assert!(u64::try_from(artifacts.len()).is_ok_and(|n| n <= MAX_ARTIFACTS));
    Ok(artifacts)
}

fn class_value(seed: &SeedRefs) -> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_retention_core::holds::standing::class_profile_value(
        &molten_retention_core::holds::standing::ClassProfileInput {
            class_name: molten_retention_core::vocab::CLASS_PRIVATE_SECRET_REF.to_string(),
            minimum_age_seconds: 0,
            maximum_age_seconds: Some(86_400),
            deletion_authority_ref: molten_retention_core::guard::synthetic_ref("authority"),
            policy_refs: seed.policy_refs.clone(),
            has_secret_redaction_hook: true,
            has_remote_gc_plan: true,
            can_compact: true,
        },
    )?)
}

fn pin_input(seed: &SeedRefs) -> molten_retention_core::holds::anchor::PinInput {
    molten_retention_core::holds::anchor::PinInput {
        object_ref: seed.object_ref.clone(),
        object_kind: OBJECT_KIND.to_string(),
        retention_class: molten_retention_core::vocab::CLASS_PRIVATE_SECRET_REF.to_string(),
        source: molten_retention_core::vocab::SOURCE_SECRET_REDACTION.to_string(),
        reason: "private repro reveal pending".to_string(),
        owner_ref: seed.owner_ref.clone(),
        expiry_ref: None,
        policy_refs: seed.policy_refs.clone(),
        evidence_refs: seed.evidence_refs.clone(),
        has_authority: true,
    }
}

fn evaluation(
    root: &super::CapabilityRetentionRoot,
    seed: &SeedRefs,
    action: &str,
) -> crate::failures::Result<molten_retention_core::holds::judge::Evaluation> {
    super::entry::holding::evaluate_with_root(super::entry::holding::EvaluationInput {
        root,
        object_ref: &seed.object_ref,
        object_kind: OBJECT_KIND,
        retention_class: molten_retention_core::vocab::CLASS_PRIVATE_SECRET_REF,
        action,
        requester_ref: &seed.owner_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &seed.policy_refs,
        evidence_refs: &seed.evidence_refs,
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
}
