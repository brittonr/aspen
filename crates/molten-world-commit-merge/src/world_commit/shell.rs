use super::WorldCommitPublicationPort;
use super::WorldImmutableObjectPort;
use super::WorldRestorePort;
use super::WorldRevisionRecheckPort;
use super::WorldRootObservationPort;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureInput {
    pub version: molten_core::world_commit::RevisionVersion,
    pub profile: molten_core::world_commit::SnapshotProfile,
    pub parents: Vec<molten_core::world_commit::WorldCommitRef>,
    pub root_kinds: Vec<molten_core::world_commit::RootKind>,
    pub bounds: molten_core::world_commit::RevisionBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureExecution {
    pub commit: Option<super::CanonicalRevision>,
    pub receipt: super::CanonicalCaptureReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreExecution {
    pub evidence_refs: Vec<String>,
}

// r[impl molten.world_commit.capture]
pub fn capture_revision<O, S, R>(
    input: &CaptureInput,
    observations: &mut O,
    store: &mut S,
    revisions: &mut R,
) -> molten_node_host::error::Result<CaptureExecution>
where
    O: WorldRootObservationPort,
    S: WorldImmutableObjectPort + WorldCommitPublicationPort,
    R: WorldRevisionRecheckPort,
{
    let profile_ref = input.profile.profile_ref.as_str();
    let preflight_issues = super::preflight_shell(input);
    if !preflight_issues.is_empty() {
        return denied_execution(profile_ref, None, super::PublicationOutcome::NotAttempted, preflight_issues);
    }
    let materials = match observe_materials(input, observations, store) {
        Ok(materials) => materials,
        Err(error) => {
            return denied_execution(profile_ref, None, super::PublicationOutcome::NotAttempted, [port_issue(&error)]);
        }
    };
    let request = molten_core::world_commit::RecordRequest {
        version: input.version,
        profile: input.profile.clone(),
        parents: input.parents.clone(),
        observations: materials.iter().map(|material| material.observation.clone()).collect(),
        bounds: input.bounds.clone(),
    };
    let plan = match molten_core::world_commit::plan_record(&request) {
        Ok(plan) => plan,
        Err(issues) => {
            return denied_execution(
                profile_ref,
                None,
                super::PublicationOutcome::NotAttempted,
                issues.iter().map(molten_core::world_commit::RecordError::code),
            );
        }
    };
    if let Err(error) = persist_missing_roots(&plan, &materials, store) {
        return denied_execution(profile_ref, Some(&plan), super::PublicationOutcome::NotAttempted, [port_issue(
            &error,
        )]);
    }
    if let Err(error) = verify_durable_roots(&plan, store) {
        return denied_execution(profile_ref, Some(&plan), super::PublicationOutcome::NotAttempted, [port_issue(
            &error,
        )]);
    }
    let rechecks = match collect_rechecks(&plan.revision_fences, revisions) {
        Ok(rechecks) => rechecks,
        Err(error) => {
            return denied_execution(profile_ref, Some(&plan), super::PublicationOutcome::NotAttempted, [port_issue(
                &error,
            )]);
        }
    };
    let comparison = molten_core::world_commit::compare_revision_rechecks(&plan, &rechecks);
    if !comparison.current {
        return denied_execution(
            profile_ref,
            Some(&plan),
            super::PublicationOutcome::NotAttempted,
            comparison.issues.iter().map(molten_core::world_commit::RecordError::code),
        );
    }
    debug_assert!(preflight_issues.is_empty());
    debug_assert!(comparison.current);
    publish_capture(input, profile_ref, plan, store)
}

fn publish_capture<S>(
    input: &CaptureInput,
    profile_ref: &str,
    plan: molten_core::world_commit::RecordPlan,
    store: &mut S,
) -> molten_node_host::error::Result<CaptureExecution>
where
    S: WorldCommitPublicationPort,
{
    let commit = super::canonical_revision(&plan.core, &input.bounds)?;
    let outcome = match store.publish_commit(&commit.commit_ref, &commit.bytes) {
        Ok(outcome) => outcome,
        Err(error) => {
            return denied_execution(profile_ref, Some(&plan), super::PublicationOutcome::Uncertain, [port_issue(
                &error,
            )]);
        }
    };
    if !outcome.is_success() {
        return denied_execution(profile_ref, Some(&plan), outcome, [
            "world commit publication did not reach a known successful outcome".to_string(),
        ]);
    }
    let receipt = super::canonical_capture_receipt(&super::CaptureReceipt {
        decision: super::CaptureDecision::Published,
        commit_ref: Some(commit.commit_ref.clone()),
        profile_ref: profile_ref.to_string(),
        persisted_roots: plan.roots_to_persist,
        revision_fences: plan.revision_fences,
        issues: Vec::new(),
        publication: outcome,
        non_claims: super::WORLD_COMMIT_NON_CLAIMS.to_vec(),
    })?;
    debug_assert!(outcome.is_success());
    debug_assert!(!commit.bytes.is_empty());
    Ok(CaptureExecution {
        commit: Some(commit),
        receipt,
    })
}

// r[impl molten.world_commit.restore]
pub fn execute_restore_plan<P: WorldRestorePort>(
    plan: &molten_core::world_commit::RestorePlan,
    port: &mut P,
) -> molten_node_host::error::Result<RestoreExecution> {
    let mut evidence_refs = Vec::with_capacity(plan.steps.len());
    for step in &plan.steps {
        let outcome = port.execute_restore_step(step).map_err(port_error)?;
        molten_preserves_shell::validate_content_ref(&outcome.evidence_ref)?;
        if outcome.step != *step {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "world restore port returned evidence for a different restore step",
            ));
        }
        evidence_refs.push(outcome.evidence_ref);
    }
    Ok(RestoreExecution { evidence_refs })
}

fn observe_materials<O, S>(
    input: &CaptureInput,
    observations: &mut O,
    objects: &S,
) -> std::result::Result<Vec<super::ObservedRootMaterial>, super::RevisionPortError>
where
    O: WorldRootObservationPort,
    S: WorldImmutableObjectPort,
{
    let mut materials = Vec::with_capacity(input.root_kinds.len());
    for kind in &input.root_kinds {
        let mut material = observations.observe_root(*kind)?;
        material.observation.durable = objects.contains_root(&material.observation.root)?;
        materials.push(material);
    }
    Ok(materials)
}

fn persist_missing_roots<S: WorldImmutableObjectPort>(
    plan: &molten_core::world_commit::RecordPlan,
    materials: &[super::ObservedRootMaterial],
    objects: &mut S,
) -> std::result::Result<(), super::RevisionPortError> {
    for root in &plan.roots_to_persist {
        let material = materials
            .iter()
            .find(|material| material.observation.root == *root)
            .ok_or_else(|| super::RevisionPortError::new("missing-root-material", root.kind().as_str()))?;
        verify_root_material(root, &material.canonical_bytes)?;
        objects.persist_root(root, &material.canonical_bytes)?;
        if !objects.contains_root(root)? {
            return Err(super::RevisionPortError::new("root-durability-unconfirmed", root.kind().as_str()));
        }
    }
    Ok(())
}

fn verify_root_material(
    root: &molten_core::world_commit::RevisionRootRef,
    bytes: &[u8],
) -> std::result::Result<(), super::RevisionPortError> {
    molten_preserves_shell::strict_canonical_decode(bytes)
        .map_err(|error| super::RevisionPortError::new("root-noncanonical", error.to_string()))?;
    let observed = molten_preserves_shell::content_ref_from_bytes(bytes);
    if observed != root.as_str() {
        return Err(super::RevisionPortError::new(
            "root-identity-mismatch",
            format!("{} expected {}, got {observed}", root.kind().as_str(), root.as_str()),
        ));
    }
    Ok(())
}

fn verify_durable_roots<S: WorldImmutableObjectPort>(
    plan: &molten_core::world_commit::RecordPlan,
    objects: &S,
) -> std::result::Result<(), super::RevisionPortError> {
    for root in &plan.core.roots {
        let bytes = objects.read_root(root)?;
        verify_root_material(root, &bytes)?;
    }
    Ok(())
}

fn collect_rechecks<R: WorldRevisionRecheckPort>(
    fences: &[molten_core::world_commit::RevisionFence],
    revisions: &mut R,
) -> std::result::Result<Vec<molten_core::world_commit::RevisionRecheck>, super::RevisionPortError> {
    fences.iter().map(|fence| revisions.recheck_revision(fence)).collect()
}

fn denied_execution(
    profile_ref: &str,
    plan: Option<&molten_core::world_commit::RecordPlan>,
    publication: super::PublicationOutcome,
    issues: impl IntoIterator<Item = String>,
) -> molten_node_host::error::Result<CaptureExecution> {
    Ok(CaptureExecution {
        commit: None,
        receipt: super::denied_capture_receipt(profile_ref, plan, publication, issues)?,
    })
}

pub(crate) fn port_issue(error: &super::RevisionPortError) -> String {
    format!("port:{}", error.class)
}

fn port_error(error: super::RevisionPortError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world commit port failed: {error}"))
}
