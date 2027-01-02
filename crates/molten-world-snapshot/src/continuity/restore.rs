//! Pure Continuity & Workspace `WorldCommit` restore planning with closure and current
//! authority/schema admission verification.

use super::capture::*;

pub const CONTINUITY_RESTORE_PLAN_SCHEMA: &str = "molten.world-commit.continuity-restore-plan.v1";

/// Pure input for planning a Continuity or Workspace `WorldCommit` restore.
///
/// Requires non-constructible [`VerifiedRestoreGrantProof`] and
/// [`VerifiedRestoreSchemaProof`] witnesses minted by verified admission helpers (never raw
/// caller-asserted booleans).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumePlanRequest<'a> {
    pub commit: &'a CanonicalCheckpointCommit,
    pub closure_request: &'a molten_core::world_commit::ClosureRequest,
    pub mantle_blobs: &'a [MantleCasBlobObservation],
    pub authority_witness: Option<&'a super::authority::VerifiedRestoreGrantProof>,
    pub schema_witness: Option<&'a super::authority::VerifiedRestoreSchemaProof>,
    pub now_tick: u64,
}

/// Canonical pure restore plan bound to the verified `WorldCommit` closure and Mantle CAS blobs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalResumePlan {
    pub commit_ref: String,
    pub world_commit_plan: molten_core::world_commit::RestorePlan,
    pub verified_mantle_blobs: Vec<String>,
    pub plan_ref: String,
    pub plan_value: preserves::IOValue,
}

/// Computes a pure Continuity snapshot restore plan without executing side effects.
///
/// Fails closed if `WorldCommit` closure is incomplete, any Mantle CAS blob fails BLAKE3/Bao
/// verification, or current authority/schema admission is not satisfied.
// r[impl molten.world_commit.continuity_snapshot_retention]
pub fn plan_checkpoint_resume(request: ResumePlanRequest<'_>) -> Result<CanonicalResumePlan, Box<CheckpointDenial>> {
    let (authority_witness, schema_witness) = verify_resume_witnesses(&request)?;
    let verified_mantle_blobs = verify_mantle_cas_closure(request.mantle_blobs)?;
    if verified_mantle_blobs != request.commit.mantle_blob_refs {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::MissingMantleCasClosure,
            "restore Mantle CAS blob set does not match committed snapshot closure",
        )));
    }

    let closure = molten_core::world_commit::validate_closure(request.closure_request);
    let world_commit_plan =
        molten_core::world_commit::plan_recover(&request.commit.commit_ref, &request.commit.core, &closure).map_err(
            |issue| {
                Box::new(build_checkpoint_denial(
                    CheckpointDenialKind::IncompleteRestoreClosure,
                    &format!("world-commit restore plan denied: {issue:?}"),
                ))
            },
        )?;

    let steps = world_commit_plan.steps.iter().map(|s| molten_preserves_shell::string(s.kind.as_str())).collect();
    let blobs = verified_mantle_blobs.iter().map(molten_preserves_shell::string).collect();
    let plan_value = molten_preserves_shell::record("continuity-restore-plan-v1", vec![
        molten_preserves_shell::string(CONTINUITY_RESTORE_PLAN_SCHEMA),
        field("commit-ref", molten_preserves_shell::string(request.commit.commit_ref.as_str())),
        field("kind", molten_preserves_shell::string(request.commit.kind.as_str())),
        field("steps", molten_preserves_shell::sequence(steps)),
        field("verified-mantle-blobs", molten_preserves_shell::sequence(blobs)),
        field("authority-witness-ref", molten_preserves_shell::string(authority_witness.witness_ref())),
        field("schema-witness-ref", molten_preserves_shell::string(schema_witness.witness_ref())),
        field(
            "current-admission-required",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(
                world_commit_plan.current_admission_required,
            )),
        ),
    ]);
    let plan_ref = molten_preserves_shell::canonical_hash(&plan_value).map_err(|err| {
        Box::new(build_checkpoint_denial(
            CheckpointDenialKind::IncompleteRestoreClosure,
            &format!("canonical restore plan hash failed: {err}"),
        ))
    })?;
    debug_assert_eq!(verified_mantle_blobs, request.commit.mantle_blob_refs);
    debug_assert!(!plan_ref.is_empty());
    Ok(CanonicalResumePlan {
        commit_ref: request.commit.commit_ref.as_str().to_string(),
        world_commit_plan,
        verified_mantle_blobs,
        plan_ref,
        plan_value,
    })
}

fn verify_resume_witnesses<'a>(
    request: &ResumePlanRequest<'a>,
) -> Result<
    (&'a super::authority::VerifiedRestoreGrantProof, &'a super::authority::VerifiedRestoreSchemaProof),
    Box<CheckpointDenial>,
> {
    let Some(authority_witness) = request.authority_witness else {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::AuthorityOrSchemaDenied,
            "continuity snapshot restore requires verified current authority witness",
        )));
    };
    let Some(schema_witness) = request.schema_witness else {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::AuthorityOrSchemaDenied,
            "continuity snapshot restore requires verified current schema witness",
        )));
    };
    if !authority_witness.is_valid_at(request.now_tick) {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::AuthorityOrSchemaDenied,
            "continuity snapshot restore authority witness is expired or inactive",
        )));
    }
    if authority_witness.commit_ref() != request.commit.commit_ref.as_str() {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::AuthorityOrSchemaDenied,
            "continuity snapshot restore authority witness commit_ref mismatch",
        )));
    }
    if schema_witness.commit_ref() != request.commit.commit_ref.as_str()
        || schema_witness.profile_ref() != request.commit.core.profile.profile_ref.as_str()
    {
        return Err(Box::new(build_checkpoint_denial(
            CheckpointDenialKind::AuthorityOrSchemaDenied,
            "continuity snapshot restore schema witness commit_ref or profile_ref mismatch",
        )));
    }
    debug_assert!(authority_witness.is_valid_at(request.now_tick));
    debug_assert_eq!(authority_witness.commit_ref(), schema_witness.commit_ref());
    Ok((authority_witness, schema_witness))
}
