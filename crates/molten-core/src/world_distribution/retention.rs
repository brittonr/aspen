#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod support;

use self::support::*;
use super::*;

// r[impl molten.world_distribution.retention_roots]
// r[impl molten.world_distribution.gc_boundary]
pub fn project_world_retention(
    request: &WorldRetentionProjectionRequest,
) -> Result<WorldRetentionReport, Vec<WorldDistributionIssue>> {
    let capacities = validate_retention_capacities(request)?;
    let mut validated = validate_retention_observations(request)?;
    let is_reference_index_complete = validated.missing_classes.is_empty()
        && validated.unresolved_remote.is_empty()
        && request.edge_inventory_complete
        && request.attribution_inventory_complete;
    let mut collected = collect_retention_inputs(request, &validated.by_class, capacities)?;
    let binding_report = classify_world_retirement(request, collected.graph_roots, is_reference_index_complete)?;
    let mut retained_refs = binding_report
        .decision
        .pin_paths
        .iter()
        .flat_map(|path| path.artifacts.iter().map(|artifact| artifact.as_str().to_string()))
        .collect::<Vec<_>>();
    retained_refs.sort();
    retained_refs.dedup();
    collected.remote_refs.sort();
    collected.remote_refs.dedup();
    collected.evidence_refs.sort();
    collected.evidence_refs.dedup();
    validated.unresolved_remote.sort();
    validated.unresolved_remote.dedup();
    Ok(WorldRetentionReport {
        snapshot_ref: request.snapshot_ref.clone(),
        generation_ref: request.generation_ref.clone(),
        retained_refs,
        remote_refs: collected.remote_refs,
        evidence_refs: collected.evidence_refs,
        missing_classes: validated.missing_classes,
        unresolved_remote: validated.unresolved_remote,
        reference_index_complete: is_reference_index_complete,
        shared_classification: binding_report.decision.classification,
        binding_report,
        observation_only: true,
        retention_authorized: false,
        deletion_authorized: false,
        non_claims: distribution_non_claims(),
    })
}

struct RetentionCapacities {
    graph_roots: usize,
    evidence: usize,
}

struct ValidatedRetentionObservations<'a> {
    by_class: alloc::collections::BTreeMap<WorldRetentionClass, &'a WorldRetentionClassObservation>,
    missing_classes: Vec<WorldRetentionClass>,
    unresolved_remote: Vec<String>,
}

struct CollectedRetentionInputs {
    graph_roots: Vec<artifact_binding_core::GraphRoot>,
    remote_refs: Vec<String>,
    evidence_refs: Vec<String>,
}

fn validate_retention_capacities(
    request: &WorldRetentionProjectionRequest,
) -> Result<RetentionCapacities, Vec<WorldDistributionIssue>> {
    if request.classes.len() > MAX_WORLD_RETENTION_CLASSES {
        return Err(vec![WorldDistributionIssue::RetentionClassLimitExceeded]);
    }
    let class_root_count = bounded_sum(request.classes.iter().map(|observation| observation.roots.len()))?;
    let lease_root_count = bounded_sum(request.remote_leases.iter().map(|lease| lease.roots.len()))?;
    let graph_roots = class_root_count
        .checked_add(lease_root_count)
        .ok_or_else(|| vec![WorldDistributionIssue::RetentionRootLimitExceeded("total".to_string())])?;
    if graph_roots > MAX_WORLD_DISTRIBUTION_OBJECTS {
        return Err(vec![WorldDistributionIssue::RetentionRootLimitExceeded("total".to_string())]);
    }
    let class_evidence_count = bounded_sum(request.classes.iter().map(|observation| observation.evidence_refs.len()))?;
    let evidence = class_evidence_count
        .checked_add(request.remote_leases.len())
        .ok_or_else(|| vec![WorldDistributionIssue::ObjectLimitExceeded])?;
    if evidence > MAX_WORLD_DISTRIBUTION_EVIDENCE_REFS {
        return Err(vec![WorldDistributionIssue::ObjectLimitExceeded]);
    }
    validate_content_ref(&request.snapshot_ref, "snapshot")?;
    validate_content_ref(&request.generation_ref, "generation")?;
    Ok(RetentionCapacities { graph_roots, evidence })
}

fn validate_retention_observations(
    request: &WorldRetentionProjectionRequest,
) -> Result<ValidatedRetentionObservations<'_>, Vec<WorldDistributionIssue>> {
    let known = request
        .projection
        .objects
        .iter()
        .map(|descriptor| descriptor.object_ref.clone())
        .collect::<alloc::collections::BTreeSet<_>>();
    let mut by_class = alloc::collections::BTreeMap::new();
    let mut issues = Vec::with_capacity(MAX_WORLD_DISTRIBUTION_EVIDENCE_REFS);
    for observation in &request.classes {
        if by_class.insert(observation.class, observation).is_some() {
            issues.push(duplicate_retention_class_issue(observation.class));
        }
        validate_class_observation(observation, &known, &mut issues);
    }
    let missing_classes = WorldRetentionClass::all()
        .into_iter()
        .filter(|class| by_class.get(class).is_none_or(|observation| !observation.observed))
        .collect::<Vec<_>>();
    issues.extend(
        missing_classes
            .iter()
            .map(|class| WorldDistributionIssue::MissingRetentionClass(class.as_str().to_string())),
    );
    let mut unresolved_remote = Vec::with_capacity(request.remote_leases.len());
    for lease in &request.remote_leases {
        validate_remote_lease(lease, &known, &mut issues);
        if lease.state.unresolved() {
            unresolved_remote.push(lease.lease_ref.clone());
        }
    }
    let has_fatal_issue = issues.iter().any(|issue| !matches!(issue, WorldDistributionIssue::MissingRetentionClass(_)));
    if has_fatal_issue {
        return Err(normalize_issues(issues));
    }
    Ok(ValidatedRetentionObservations {
        by_class,
        missing_classes,
        unresolved_remote,
    })
}

fn duplicate_retention_class_issue(class: WorldRetentionClass) -> WorldDistributionIssue {
    WorldDistributionIssue::DuplicateRetentionClass(class.as_str().to_string())
}

fn collect_retention_inputs(
    request: &WorldRetentionProjectionRequest,
    by_class: &alloc::collections::BTreeMap<WorldRetentionClass, &WorldRetentionClassObservation>,
    capacities: RetentionCapacities,
) -> Result<CollectedRetentionInputs, Vec<WorldDistributionIssue>> {
    let mut graph_roots = Vec::with_capacity(capacities.graph_roots);
    let mut evidence_refs = Vec::with_capacity(capacities.evidence);
    for observation in by_class.values().filter(|observation| observation.observed) {
        evidence_refs.extend(observation.evidence_refs.iter().cloned());
        for object in &observation.roots {
            graph_roots.push(binding_root(observation.class, &observation.owner_ref, object)?);
        }
    }
    let mut remote_refs = Vec::with_capacity(request.remote_leases.len());
    for lease in &request.remote_leases {
        evidence_refs.push(lease.evidence_ref.clone());
        if lease.state.retains_roots() {
            remote_refs.push(lease.lease_ref.clone());
            for object in &lease.roots {
                graph_roots.push(binding_root(WorldRetentionClass::RemoteLease, &lease.peer_ref, object)?);
            }
        }
    }
    graph_roots.sort_by(|left, right| {
        left.class
            .as_str()
            .cmp(right.class.as_str())
            .then_with(|| left.id.as_str().cmp(right.id.as_str()))
            .then_with(|| left.target.as_str().cmp(right.target.as_str()))
    });
    graph_roots.dedup();
    Ok(CollectedRetentionInputs {
        graph_roots,
        remote_refs,
        evidence_refs,
    })
}

fn classify_world_retirement(
    request: &WorldRetentionProjectionRequest,
    graph_roots: Vec<artifact_binding_core::GraphRoot>,
    is_reference_index_complete: bool,
) -> Result<WorldBindingReachabilityReport, Vec<WorldDistributionIssue>> {
    let snapshot = artifact_binding_core::SnapshotId::try_new(&request.snapshot_ref, WORLD_BINDING_IDENTIFIER_BYTES)
        .map_err(|error| {
            vec![WorldDistributionIssue::RetentionBindingDenied(format!(
                "snapshot:{error:?}"
            ))]
        })?;
    let generation =
        artifact_binding_core::GenerationId::try_new(&request.generation_ref, WORLD_BINDING_IDENTIFIER_BYTES).map_err(
            |error| {
                vec![WorldDistributionIssue::RetentionBindingDenied(format!(
                    "generation:{error:?}"
                ))]
            },
        )?;
    let edges = binding_edges(&request.projection)?;
    let attributions = request
        .projection
        .objects
        .iter()
        .map(|descriptor| {
            Ok(artifact_binding_core::ArtifactAttribution {
                snapshot: snapshot.clone(),
                artifact: artifact(descriptor.object_ref.as_str())?,
                ownership: artifact_binding_core::GenerationAttribution::Exclusive(generation.clone()),
            })
        })
        .collect::<Result<Vec<_>, Vec<WorldDistributionIssue>>>()?;
    if attributions.len() > MAX_WORLD_DISTRIBUTION_OBJECTS {
        return Err(vec![WorldDistributionIssue::ObjectLimitExceeded]);
    }
    let class = binding_root_class()?;
    let decision = artifact_binding_core::classify_retirement(
        &artifact_binding_core::RetirementRequest {
            generation,
            declared_root_classes: vec![class.clone()],
            graph: artifact_binding_core::ReachabilitySnapshot {
                id: snapshot.clone(),
                roots: graph_roots,
                edges,
            },
            attributions,
            completeness: artifact_binding_core::RetirementCompleteness {
                snapshot,
                root_classes: vec![artifact_binding_core::RootClassCompleteness {
                    class,
                    complete: is_reference_index_complete,
                }],
                edge_inventory_complete: is_reference_index_complete,
                attribution_inventory_complete: is_reference_index_complete,
            },
        },
        binding_limits(),
    )
    .map_err(|error| vec![WorldDistributionIssue::RetentionBindingDenied(format!("{error:?}"))])?;
    Ok(WorldBindingReachabilityReport {
        decision,
        observation_only: true,
        retention_authorized: false,
        deletion_authorized: false,
    })
}
