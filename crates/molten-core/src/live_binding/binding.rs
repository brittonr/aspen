// r[impl molten.artifacts.live_binding.core_adoption]
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub fn validate_source_pins(observation: &super::SourcePinObservation) -> super::SourcePinReport {
    let is_artifact_binding_exact = observation.artifact_binding_source == super::ARTIFACT_BINDING_SOURCE
        && observation.artifact_binding_revision == super::ARTIFACT_BINDING_REVISION;
    let is_kamacite_exact = observation.kamacite_source == super::KAMACITE_SEMANTIC_SOURCE
        && observation.kamacite_revision == super::KAMACITE_SEMANTIC_REVISION;
    super::SourcePinReport {
        artifact_binding_exact: is_artifact_binding_exact,
        kamacite_exact: is_kamacite_exact,
        release_eligible: is_artifact_binding_exact && is_kamacite_exact,
    }
}

fn require_product_gates(gates: &super::ProductGateFacts) -> Result<(), super::LiveBindingError> {
    let required = [
        ("target-loaded", gates.target_loaded),
        ("target-verified", gates.target_verified),
        ("product-compatible", gates.product_compatible),
        ("migration-satisfied", !gates.migration_required || gates.migration_satisfied),
        ("authority-admitted", gates.authority_admitted),
        ("policy-admitted", gates.policy_admitted),
        ("provenance-admitted", gates.provenance_admitted),
        ("resource-admitted", gates.resource_admitted),
        ("lifecycle-admitted", gates.lifecycle_admitted),
    ];
    for (gate, admitted) in required {
        if !admitted {
            return Err(super::LiveBindingError::ProductGateDenied { gate });
        }
    }
    Ok(())
}

// r[impl molten.artifacts.live_binding.cutover]
// r[impl molten.artifacts.live_binding.non_authority]
pub fn plan_cutover(input: &super::CutoverRequest) -> Result<super::CutoverPlan, super::LiveBindingError> {
    require_product_gates(&input.gates)?;
    let shared_plan = artifact_binding_core::plan_transition(&input.transition)
        .map_err(|error| super::LiveBindingError::SharedTransition(format!("{error:?}")))?;
    Ok(super::CutoverPlan {
        shared_plan,
        publication_authorized: false,
        non_claims: super::BINDING_NON_CLAIMS.iter().map(|claim| (*claim).to_string()).collect(),
    })
}

// r[impl molten.artifacts.live_binding.unit_resolution]
pub fn resolve_unit_once(input: &super::UnitResolutionInput) -> Result<super::UnitResolution, super::LiveBindingError> {
    let is_late_bound = matches!(input.request, artifact_binding_core::ResolutionRequest::LateBound(_));
    if input.nested_lookup && is_late_bound && !input.nested_late_binding_declared {
        return Err(super::LiveBindingError::ImplicitNestedLateBinding);
    }
    let shared_resolution = artifact_binding_core::resolve(
        &input.request,
        input.snapshot.as_ref(),
        artifact_binding_core::ResolutionLimits {
            max_bindings: super::SNAPSHOT_BINDING_LIMIT,
        },
    )
    .map_err(|error| super::LiveBindingError::SharedResolution(format!("{error:?}")))?;
    let matching = input
        .closures
        .iter()
        .filter(|closure| closure.artifact == shared_resolution.target)
        .collect::<Vec<_>>();
    if matching.is_empty() {
        return Err(super::LiveBindingError::MissingDependencyClosure);
    }
    if matching.len() != 1 {
        return Err(super::LiveBindingError::DuplicateDependencyClosure);
    }
    let mut pinned_dependencies = matching[0].dependencies.clone();
    pinned_dependencies.sort();
    pinned_dependencies.dedup();
    debug_assert_eq!(matching.len(), 1);
    debug_assert!(pinned_dependencies.windows(2).all(|pair| pair[0] < pair[1]));
    Ok(super::UnitResolution {
        boundary: input.boundary,
        shared_resolution,
        pinned_dependencies,
        nested_lookup_authorized: input.nested_lookup && input.nested_late_binding_declared,
        non_claims: super::BINDING_NON_CLAIMS.iter().map(|claim| (*claim).to_string()).collect(),
    })
}

// r[impl molten.artifacts.live_binding.unit_resolution]
pub fn resolve_system_extension_callback(
    input: &super::SystemExtensionCallbackInput,
) -> Result<super::UnitResolution, super::LiveBindingError> {
    if input.profile != super::SYSTEM_EXTENSION_LATE_BINDING_PILOT_PROFILE
        || input.resolution.boundary != super::UnitBoundary::CallbackPass
    {
        return Err(super::LiveBindingError::UnsupportedLateBindingProfile);
    }
    resolve_unit_once(&input.resolution)
}

fn declared_root_classes() -> Result<Vec<artifact_binding_core::RootClassId>, super::LiveBindingError> {
    super::REQUIRED_ROOT_CLASSES.iter().map(|class| super::root_class(class)).collect()
}

fn normalized_completeness(
    input: &super::RootInventoryInput,
) -> Result<Vec<artifact_binding_core::RootClassCompleteness>, super::LiveBindingError> {
    let declared = declared_root_classes()?;
    let mut observations = Vec::with_capacity(declared.len());
    for class in declared {
        let is_supplied = input
            .class_completeness
            .iter()
            .find(|observation| observation.class == class)
            .is_some_and(|observation| observation.complete);
        observations.push(artifact_binding_core::RootClassCompleteness {
            class,
            complete: input.instrumented && is_supplied,
        });
    }
    Ok(observations)
}

fn validate_inventory_classes(input: &super::RootInventoryInput) -> Result<(), super::LiveBindingError> {
    let declared = declared_root_classes()?;
    for root in &input.roots {
        if !declared.contains(&root.class) {
            return Err(super::LiveBindingError::InvalidRootClass(root.class.as_str().to_string()));
        }
    }
    for observation in &input.class_completeness {
        if !declared.contains(&observation.class) {
            return Err(super::LiveBindingError::InvalidRootClass(observation.class.as_str().to_string()));
        }
    }
    Ok(())
}

fn retirement_limits() -> artifact_binding_core::RetirementLimits {
    artifact_binding_core::RetirementLimits {
        reachability: artifact_binding_core::ReachabilityLimits {
            max_roots: super::ROOT_LIMIT,
            max_edges: super::EDGE_LIMIT,
            max_nodes: super::REACHABLE_NODE_LIMIT,
            max_path_nodes: super::PIN_PATH_NODE_LIMIT,
            max_diagnostics: super::DIAGNOSTIC_LIMIT,
        },
        max_attributions: super::ATTRIBUTION_LIMIT,
        max_root_classes: super::ROOT_CLASS_LIMIT,
        max_issues: super::RETIREMENT_ISSUE_LIMIT,
    }
}

// r[impl molten.retirement.root_inventory]
// r[impl molten.retirement.classification]
// r[impl molten.retirement.gc_boundary]
pub fn classify_generation(
    input: &super::RootInventoryInput,
) -> Result<super::RetirementReport, super::LiveBindingError> {
    validate_inventory_classes(input)?;
    let request = artifact_binding_core::RetirementRequest {
        generation: input.generation.clone(),
        declared_root_classes: declared_root_classes()?,
        graph: artifact_binding_core::ReachabilitySnapshot {
            id: input.snapshot.clone(),
            roots: input.roots.clone(),
            edges: input.edges.clone(),
        },
        attributions: input.attributions.clone(),
        completeness: artifact_binding_core::RetirementCompleteness {
            snapshot: input.snapshot.clone(),
            root_classes: normalized_completeness(input)?,
            edge_inventory_complete: input.instrumented && input.edge_inventory_complete,
            attribution_inventory_complete: input.instrumented && input.attribution_inventory_complete,
        },
    };
    let decision = artifact_binding_core::classify_retirement(&request, retirement_limits())
        .map_err(|error| super::LiveBindingError::SharedRetirement(format!("{error:?}")))?;
    debug_assert!(!request.declared_root_classes.is_empty());
    debug_assert_eq!(request.graph.id, input.snapshot);
    Ok(super::RetirementReport {
        profile: input.profile.clone(),
        snapshot: input.snapshot.clone(),
        decision,
        observation_only: true,
        retention_authorized: false,
        deletion_authorized: false,
        non_claims: super::BINDING_NON_CLAIMS.iter().map(|claim| (*claim).to_string()).collect(),
    })
}

fn transition_diagnostic(error: &artifact_binding_core::TransitionError) -> super::DeployDiagnostic {
    match error {
        artifact_binding_core::TransitionError::CompatibilityMissing
        | artifact_binding_core::TransitionError::CompatibilityBindingMismatch
        | artifact_binding_core::TransitionError::CompatibilityRejected => super::DeployDiagnostic::IncompatibleTarget,
        artifact_binding_core::TransitionError::SuccessorReachabilityMissing
        | artifact_binding_core::TransitionError::SuccessorReachabilityBindingMismatch
        | artifact_binding_core::TransitionError::SuccessorUnreachable => super::DeployDiagnostic::UnreachableSuccessor,
        artifact_binding_core::TransitionError::StaleBindingKey
        | artifact_binding_core::TransitionError::StaleRevision { .. }
        | artifact_binding_core::TransitionError::StaleTarget
        | artifact_binding_core::TransitionError::SnapshotMismatch
        | artifact_binding_core::TransitionError::CurrentBindingInactive
        | artifact_binding_core::TransitionError::SuccessorKeyMismatch
        | artifact_binding_core::TransitionError::RevisionOverflow
        | artifact_binding_core::TransitionError::NonSuccessorRevision { .. }
        | artifact_binding_core::TransitionError::SuccessorSnapshotMismatch => {
            super::DeployDiagnostic::StaleCompareAndSwap
        }
    }
}

// r[impl molten.retirement.deploy_diagnostics]
pub fn diagnose_transition(error: &artifact_binding_core::TransitionError) -> Vec<super::DeployDiagnostic> {
    vec![transition_diagnostic(error)]
}

fn retirement_issue_diagnostic(issue: &artifact_binding_core::RetirementIssue) -> Option<super::DeployDiagnostic> {
    match issue {
        artifact_binding_core::RetirementIssue::IncompleteRootClass { class }
        | artifact_binding_core::RetirementIssue::UndeclaredRootClass { class } => {
            Some(super::DeployDiagnostic::IncompleteRootInventory {
                root_class: class.as_str().to_string(),
            })
        }
        artifact_binding_core::RetirementIssue::MalformedSharedAttribution { .. }
        | artifact_binding_core::RetirementIssue::ContradictoryAttribution { .. } => {
            Some(super::DeployDiagnostic::AmbiguousAttribution)
        }
        artifact_binding_core::RetirementIssue::EdgeInventoryIncomplete
        | artifact_binding_core::RetirementIssue::AttributionInventoryIncomplete
        | artifact_binding_core::RetirementIssue::MissingAttribution { .. }
        | artifact_binding_core::RetirementIssue::GenerationScopedRootLive { .. }
        | artifact_binding_core::RetirementIssue::ExclusiveArtifactLive { .. }
        | artifact_binding_core::RetirementIssue::IssuesTruncated { .. } => None,
    }
}

fn live_pin_path_diagnostic(path: &artifact_binding_core::PinPath) -> super::DeployDiagnostic {
    super::DeployDiagnostic::LivePinPath {
        root_class: path.root_class.as_str().to_string(),
        root_id: path.root_id.as_str().to_string(),
        target: path.target.as_str().to_string(),
    }
}

// r[impl molten.retirement.trace_report]
pub fn diagnose_retirement(report: &super::RetirementReport) -> Vec<super::DeployDiagnostic> {
    let mut diagnostics: Vec<super::DeployDiagnostic> = report
        .decision
        .issues
        .iter()
        .filter_map(retirement_issue_diagnostic)
        .chain(report.decision.pin_paths.iter().map(live_pin_path_diagnostic))
        .collect();
    diagnostics.sort_by(|left, right| format!("{left:?}").cmp(&format!("{right:?}")));
    diagnostics.dedup();
    diagnostics
}

pub fn retirement_is_complete(report: &super::RetirementReport) -> bool {
    report.decision.classification == artifact_binding_core::RetirementClassification::Retired
}
