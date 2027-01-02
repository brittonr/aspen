use super::WorldMergeAuthorityPort;
use super::WorldMergeCommitPort;
use super::WorldMergeConflictPort;
use super::WorldMergeHandlerPort;
use super::WorldMergeMigrationPort;
use super::WorldMergeObjectPort;

const DECISION_PUBLISHED: &str = "published";
const DECISION_CONFLICT: &str = "conflict";
const NO_AUTHORITY_OBSERVATION_DOMAIN: &str = "molten.world-merge.no-authority-observation.v1";

pub fn prepare_join_plan<O, M, H>(
    objects: &mut O,
    migrations: &mut M,
    handlers: &mut H,
    request: &molten_core::world_merge::JoinRequest,
) -> molten_node_host::error::Result<molten_core::world_merge::JoinPlan>
where
    O: WorldMergeObjectPort,
    M: WorldMergeMigrationPort,
    H: WorldMergeHandlerPort,
{
    let mut loaded = request.clone();
    for root in &mut loaded.roots {
        load_value(objects, &mut root.base, loaded.bounds.max_value_bytes)?;
        load_value(objects, &mut root.left, loaded.bounds.max_value_bytes)?;
        load_value(objects, &mut root.right, loaded.bounds.max_value_bytes)?;
    }
    let conversions = molten_core::world_merge::admit_join_migrations(&loaded).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("world merge migration admission denied: {issues:?}"))
    })?;
    let mut materializations = Vec::with_capacity(conversions.len());
    for conversion in &conversions {
        let root = loaded.roots.iter().find(|root| root.kind == conversion.kind()).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("admitted migration root is unavailable")
        })?;
        let source = conversion.side().value(root).canonical_bytes.as_deref().ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("admitted migration source bytes are unavailable")
        })?;
        let result = migrations.materialize_migration(conversion, source).map_err(port_error)?;
        materializations.push(
            molten_core::world_merge::validate_join_evolution_outcome(conversion, result)
                .map_err(migration_result_error)?,
        );
    }
    let application_profiles = loaded
        .profile
        .root_modes
        .iter()
        .filter_map(|(kind, mode)| {
            (*mode == molten_core::world_merge::JoinMode::ApplicationHandler)
                .then(|| loaded.profile.handlers.get(kind))
                .flatten()
        })
        .collect::<Vec<_>>();
    if application_profiles.len() > 1 {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "one merge plan supports at most one application handler profile",
        ));
    }
    let handler = application_profiles
        .first()
        .map(|profile| handlers.load_handler(profile).map_err(port_error))
        .transpose()?;
    debug_assert_eq!(materializations.len(), conversions.len());
    debug_assert!(application_profiles.len() <= 1);
    molten_core::world_merge::plan_join(loaded, materializations, handler.as_deref()).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("world merge planning denied: {issues:?}"))
    })
}

pub struct JoinPublicationRequest<'a> {
    pub plan: &'a molten_core::world_merge::JoinPlan,
    pub policy_ref: &'a molten_core::world_merge::WorldMergePolicyRef,
}

#[derive(Debug, Clone)]
pub struct JoinPublicationResult {
    pub result_commit: Option<molten_core::world_commit::WorldCommitRef>,
    pub output_roots: Vec<molten_core::world_commit::RevisionRootRef>,
    pub conflicts: Vec<super::CanonicalJoinConflict>,
    pub receipt: super::CanonicalJoinResult,
}

pub fn publish_join<O, C, A, P>(
    objects: &mut O,
    conflicts: &mut C,
    authority: &mut A,
    commits: &mut P,
    request: &JoinPublicationRequest<'_>,
) -> molten_node_host::error::Result<JoinPublicationResult>
where
    O: WorldMergeObjectPort,
    C: WorldMergeConflictPort,
    A: WorldMergeAuthorityPort,
    P: WorldMergeCommitPort,
{
    molten_core::world_merge::validate_world_merge_plan(request.plan).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("world merge publication denied: {issue:?}"))
    })?;
    if !request.plan.conflicts.is_empty() {
        return persist_conflicts(conflicts, request.plan);
    }
    let authority_ref = authority
        .recheck_merge_authority(&request.plan.source_heads, request.policy_ref)
        .map_err(port_error)?;
    let mut output_roots = Vec::with_capacity(request.plan.outputs.len());
    for output in &request.plan.outputs {
        match &output.output {
            molten_core::world_merge::JoinOutput::Absent => {}
            molten_core::world_merge::JoinOutput::Selected(root) => output_roots.push(root.clone()),
            molten_core::world_merge::JoinOutput::Generated(generated) => {
                let (expected_root, bytes) = super::canonical_generated_root(output)?;
                let observed =
                    objects.persist_generated_root(output.kind, &generated.schema, &bytes).map_err(port_error)?;
                if observed != expected_root {
                    return Err(molten_node_host::error::Failure::invalid_harness(
                        "generated merge root identity changed during publication",
                    ));
                }
                output_roots.push(observed);
            }
        }
    }
    let result_commit = commits
        .publish_merge_commit(&request.plan.base_head, &request.plan.source_heads, &output_roots)
        .map_err(port_error)?;
    let receipt = super::canonical_join_result(&super::JoinResultInput {
        plan: request.plan,
        result_commit: Some(&result_commit),
        output_roots: &output_roots,
        authority_ref: &authority_ref,
        decision: DECISION_PUBLISHED,
        issues: &[],
    })?;
    debug_assert!(request.plan.conflicts.is_empty());
    debug_assert!(!receipt.bytes.is_empty());
    Ok(JoinPublicationResult {
        result_commit: Some(result_commit),
        output_roots,
        conflicts: Vec::new(),
        receipt,
    })
}

fn persist_conflicts<C: WorldMergeConflictPort>(
    store: &mut C,
    plan: &molten_core::world_merge::JoinPlan,
) -> molten_node_host::error::Result<JoinPublicationResult> {
    let mut canonical_conflicts = Vec::with_capacity(plan.conflicts.len());
    for conflict in &plan.conflicts {
        let canonical = super::canonical_join_conflict(plan, conflict)?;
        store.persist_conflict(&canonical.conflict_ref, &canonical.bytes).map_err(port_error)?;
        canonical_conflicts.push(canonical);
    }
    let authority_ref = format!("blake3:{}", blake3::hash(NO_AUTHORITY_OBSERVATION_DOMAIN.as_bytes()).to_hex());
    let issue_codes = vec!["unresolved-conflicts".to_string()];
    let receipt = super::canonical_join_result(&super::JoinResultInput {
        plan,
        result_commit: None,
        output_roots: &[],
        authority_ref: &authority_ref,
        decision: DECISION_CONFLICT,
        issues: &issue_codes,
    })?;
    debug_assert_eq!(canonical_conflicts.len(), plan.conflicts.len());
    debug_assert!(!receipt.bytes.is_empty());
    Ok(JoinPublicationResult {
        result_commit: None,
        output_roots: Vec::new(),
        conflicts: canonical_conflicts,
        receipt,
    })
}

fn load_value<O: WorldMergeObjectPort>(
    objects: &mut O,
    value: &mut molten_core::world_merge::JoinValue,
    maximum_bytes: u64,
) -> molten_node_host::error::Result<()> {
    if value.canonical_bytes.is_some() {
        return Ok(());
    }
    let Some(root) = value.root.as_ref() else {
        return Ok(());
    };
    value.canonical_bytes = Some(objects.load_root(root, maximum_bytes).map_err(port_error)?);
    Ok(())
}

fn migration_result_error(issue: molten_core::world_merge::JoinIssue) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world merge migration result denied: {issue:?}"))
}

fn port_error(error: super::JoinPortError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world-merge port failed: {error}"))
}
