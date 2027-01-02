//! Fail-closed Continuity & Mesh Drop (`onix.mesh.drop.v1`) `WorldCommit` capture with Mantle
//! CAS (BLAKE3 + Bao) closure verification and mutable revision-fence drift detection.

mod types;

pub use types::CONTINUITY_WORLD_COMMIT_DENIAL_SCHEMA;
pub use types::CONTINUITY_WORLD_COMMIT_RECEIPT_SCHEMA;
pub use types::CanonicalCheckpointCommit;
pub use types::CheckpointDenial;
pub use types::CheckpointDenialKind;
pub use types::CheckpointKind;
pub use types::CheckpointSealRequest;
pub use types::MantleCasBlobObservation;
pub use types::ProllyNodeObservation;

/// Validates closure, mutable revision fences, and typed Mantle CAS (BLAKE3 + Bao) references
/// before publishing a canonical `molten-world-commit-v1` Continuity snapshot commit.
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
pub fn record_checkpoint_commit(
    request: &CheckpointSealRequest,
) -> Result<CanonicalCheckpointCommit, Box<CheckpointDenial>> {
    let prolly_root = parse_blake3_ref(LabeledRef {
        raw: &request.prolly_root_ref,
        label: "prolly-root-ref",
    })?;
    let cohort_ref = parse_blake3_ref(LabeledRef {
        raw: &request.retention_cohort_ref,
        label: "retention-cohort-ref",
    })?;
    verify_prolly_closure(&request.prolly_nodes)?;
    let mantle_blob_refs = verify_mantle_cas_closure(&request.mantle_blobs)?;

    let plan = molten_core::world_commit::plan_record(&request.capture_request).map_err(|issues| {
        Box::new(build_checkpoint_denial(
            CheckpointDenialKind::WorldCommitCoreDenied,
            &format!("world-commit capture plan denied: {issues:?}"),
        ))
    })?;
    verify_prolly_root_bound_in_core(&plan, prolly_root.as_str())?;

    let fence_cmp = molten_core::world_commit::compare_revision_rechecks(&plan, &request.rechecks);
    if !fence_cmp.current {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::RevisionFenceDrifted,
            &format!("mutable revision fence drifted during capture: {:?}", fence_cmp.issues),
        )));
    }
    debug_assert!(fence_cmp.current);
    debug_assert!(!mantle_blob_refs.is_empty());
    publish_canonical_commit(request, plan.core, prolly_root, cohort_ref, mantle_blob_refs)
}

fn publish_canonical_commit(
    request: &CheckpointSealRequest,
    core: molten_core::world_commit::RevisionBase,
    prolly_root: molten_preserves_core::identity::ContentRef,
    cohort_ref: molten_preserves_core::identity::ContentRef,
    mantle_blob_refs: Vec<String>,
) -> Result<CanonicalCheckpointCommit, Box<CheckpointDenial>> {
    let commit_value = canonical_commit_core_value(&core);
    let commit_bytes = molten_preserves_shell::canonical_bytes(&commit_value).map_err(|err| {
        Box::new(build_checkpoint_denial(
            CheckpointDenialKind::WorldCommitCoreDenied,
            &format!("canonical world-commit encode failed: {err}"),
        ))
    })?;
    let commit_digest = molten_preserves_core::identity::domain_ref(
        molten_core::world_commit::WORLD_COMMIT_ARTIFACT_AUTH_PROFILE,
        &commit_bytes,
    );
    let commit_ref = molten_core::world_commit::WorldCommitRef::new(commit_digest.as_str()).map_err(|err| {
        Box::new(build_checkpoint_denial(
            CheckpointDenialKind::InvalidContentRef,
            &format!("derived commit ref invalid: {err:?}"),
        ))
    })?;

    let receipt_value = canonical_receipt_value(&ReceiptBuildInput {
        kind: request.kind,
        namespace_id: &request.namespace_id,
        commit_ref: commit_ref.as_str(),
        prolly_root_ref: prolly_root.as_str(),
        mantle_blob_refs: &mantle_blob_refs,
        retention_cohort_ref: cohort_ref.as_str(),
    });
    let receipt_ref = molten_preserves_shell::canonical_hash(&receipt_value).map_err(|err| {
        Box::new(build_checkpoint_denial(
            CheckpointDenialKind::WorldCommitCoreDenied,
            &format!("capture receipt hash failed: {err}"),
        ))
    })?;

    debug_assert!(!commit_bytes.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(CanonicalCheckpointCommit {
        kind: request.kind,
        commit_ref,
        core,
        prolly_root_ref: prolly_root.into_string(),
        mantle_blob_refs,
        retention_cohort_ref: cohort_ref.into_string(),
        commit_value,
        receipt_ref,
        receipt_value,
    })
}

fn verify_prolly_closure(nodes: &[ProllyNodeObservation]) -> Result<(), Box<CheckpointDenial>> {
    if nodes.is_empty() {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::MissingProllyClosure,
            "continuity snapshot requires verified Prolly subtree closure",
        )));
    }
    for node in nodes {
        parse_blake3_ref(LabeledRef {
            raw: &node.node_ref,
            label: "prolly-node-ref",
        })?;
        if !node.is_present || !node.is_identity_verified {
            return Err(Box::new(build_checkpoint_denial(
                CheckpointDenialKind::MissingProllyClosure,
                &format!("Prolly subtree node {} missing or failed identity verification", node.node_ref),
            )));
        }
    }
    debug_assert!(!nodes.is_empty());
    debug_assert!(nodes.iter().all(|node| node.is_present && node.is_identity_verified));
    Ok(())
}

pub(super) fn verify_mantle_cas_closure(
    blobs: &[MantleCasBlobObservation],
) -> Result<Vec<String>, Box<CheckpointDenial>> {
    if blobs.is_empty() {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::MissingMantleCasClosure,
            "continuity snapshot requires at least one verified Mantle CAS blob",
        )));
    }
    let mut refs = Vec::with_capacity(blobs.len());
    for blob in blobs {
        let parsed = parse_blake3_ref(LabeledRef {
            raw: &blob.blob_ref,
            label: "mantle-cas-blob-ref",
        })?;
        if let Some(bao) = blob.bao_outboard_ref.as_deref() {
            parse_blake3_ref(LabeledRef {
                raw: bao,
                label: "mantle-cas-bao-outboard-ref",
            })?;
        }
        if !blob.is_present || !blob.is_blake3_verified || !blob.is_bao_verified {
            return Err(Box::new(build_checkpoint_denial(
                CheckpointDenialKind::MissingMantleCasClosure,
                &format!("Mantle CAS blob {} missing or failed BLAKE3/Bao verification", blob.blob_ref),
            )));
        }
        refs.push(parsed.into_string());
    }
    refs.sort();
    refs.dedup();
    debug_assert!(!refs.is_empty());
    debug_assert!(refs.len() <= blobs.len());
    Ok(refs)
}

fn verify_prolly_root_bound_in_core(
    plan: &molten_core::world_commit::RecordPlan,
    prolly_root_ref: &str,
) -> Result<(), Box<CheckpointDenial>> {
    let durable = plan.core.roots.iter().find(|r| r.kind() == molten_core::world_commit::RootKind::DurableState);
    match durable {
        Some(root) if root.as_str() == prolly_root_ref => Ok(()),
        Some(root) => Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::ProllyRootMismatch,
            &format!("durable-state root {} does not match prolly_root_ref {prolly_root_ref}", root.as_str()),
        ))),
        None => Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::ProllyRootMismatch,
            "world-commit core is missing RootKind::DurableState for Prolly root binding",
        ))),
    }
}

struct LabeledRef<'a> {
    raw: &'a str,
    label: &'a str,
}

fn parse_blake3_ref(
    input: LabeledRef<'_>,
) -> Result<molten_preserves_core::identity::ContentRef, Box<CheckpointDenial>> {
    molten_preserves_core::identity::ContentRef::parse(input.raw).map_err(|err| {
        Box::new(build_checkpoint_denial(
            CheckpointDenialKind::InvalidContentRef,
            &format!("{} must be canonical lowercase blake3 ref, got `{}`: {err}", input.label, input.raw),
        ))
    })
}

fn canonical_commit_core_value(core: &molten_core::world_commit::RevisionBase) -> preserves::IOValue {
    let parents: Vec<_> = core.parents.iter().map(|p| molten_preserves_shell::string(p.as_str())).collect();
    let roots: Vec<_> = core
        .roots
        .iter()
        .map(|r| {
            molten_preserves_shell::record("root", vec![
                molten_preserves_shell::string(r.kind().as_str()),
                molten_preserves_shell::string(r.as_str()),
            ])
        })
        .collect();
    let required = core
        .completeness
        .required_roots
        .iter()
        .map(|k| molten_preserves_shell::string(k.as_str()))
        .collect();
    debug_assert_eq!(parents.len(), core.parents.len());
    debug_assert_eq!(roots.len(), core.roots.len());
    molten_preserves_shell::record("molten-world-commit-v1", vec![
        molten_preserves_shell::string(molten_core::world_commit::WORLD_COMMIT_SCHEMA),
        field("version", molten_preserves_shell::string(core.version.as_str())),
        field("profile-kind", molten_preserves_shell::string(core.profile.kind.as_str())),
        field("profile-ref", molten_preserves_shell::string(core.profile.profile_ref.as_str())),
        field("parents", molten_preserves_shell::sequence(parents)),
        field("roots", molten_preserves_shell::sequence(roots)),
        field("completeness", molten_preserves_shell::sequence(required)),
    ])
}

struct ReceiptBuildInput<'a> {
    kind: CheckpointKind,
    namespace_id: &'a str,
    commit_ref: &'a str,
    prolly_root_ref: &'a str,
    mantle_blob_refs: &'a [String],
    retention_cohort_ref: &'a str,
}

fn canonical_receipt_value(input: &ReceiptBuildInput<'_>) -> preserves::IOValue {
    let blobs = input.mantle_blob_refs.iter().map(molten_preserves_shell::string).collect();
    molten_preserves_shell::record("continuity-world-commit-receipt-v1", vec![
        molten_preserves_shell::string(CONTINUITY_WORLD_COMMIT_RECEIPT_SCHEMA),
        field("kind", molten_preserves_shell::string(input.kind.as_str())),
        field("namespace-id", molten_preserves_shell::string(input.namespace_id)),
        field("commit-ref", molten_preserves_shell::string(input.commit_ref)),
        field("prolly-root-ref", molten_preserves_shell::string(input.prolly_root_ref)),
        field("mantle-blob-refs", molten_preserves_shell::sequence(blobs)),
        field("retention-cohort-ref", molten_preserves_shell::string(input.retention_cohort_ref)),
    ])
}

pub(super) fn build_checkpoint_denial(kind: CheckpointDenialKind, detail: &str) -> CheckpointDenial {
    let value = molten_preserves_shell::record("continuity-world-commit-denial-v1", vec![
        molten_preserves_shell::string(CONTINUITY_WORLD_COMMIT_DENIAL_SCHEMA),
        field("kind", molten_preserves_shell::string(kind.as_str())),
        field("detail", molten_preserves_shell::string(detail)),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value).unwrap_or_else(|_| {
        molten_preserves_core::identity::domain_ref(
            "molten.world-commit.continuity-denial-fallback.v1",
            detail.as_bytes(),
        )
        .into_string()
    });
    debug_assert!(!kind.as_str().is_empty());
    debug_assert!(!receipt_ref.is_empty());
    CheckpointDenial {
        kind,
        detail: detail.to_string(),
        receipt_ref,
        value,
    }
}

pub(super) fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}
