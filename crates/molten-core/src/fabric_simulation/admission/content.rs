use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_workload(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    if manifest.workload.is_empty() {
        issues.push_item(WorldIssue::EmptyCollection("workload"));
    }
    let mut sequences = alloc::collections::BTreeSet::new();
    let mut ordered = manifest.workload.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|step| step.sequence);
    let mut expected = FIRST_WORKLOAD_SEQUENCE;
    for step in &ordered {
        if !sequences.insert(step.sequence) {
            issues.push_item(WorldIssue::DuplicateWorkloadSequence(step.sequence));
        }
        if step.sequence != expected {
            issues.push_item(WorldIssue::WorkloadSequenceGap {
                expected,
                actual: step.sequence,
            });
        }
        match expected.checked_add(1) {
            Some(next) => expected = next,
            None => issues.push_item(WorldIssue::StructuralBoundExceeded {
                field: "workload-sequence",
                actual: expected,
                maximum: u64::MAX,
            }),
        }
        validate_ref(crate::shared::FieldTag("workload-request-ref"), &step.request_ref, issues);
        validate_identifier(crate::shared::FieldTag("workload-node-id"), &step.node_id, issues);
        let matching = manifest.nodes.iter().find(|node| node.node_id == step.node_id);
        let Some(node) = matching else {
            issues.push_item(WorldIssue::WorkloadNodeUnknown(step.node_id.clone()));
            continue;
        };
        let expected_service = service_kind_from_id(&node.service_id);
        if let Some(expected_service) = expected_service
            && expected_service != step.service
        {
            issues.push_item(WorldIssue::WorkloadServiceMismatch {
                node_id: node.node_id.clone(),
                expected: expected_service,
                actual: step.service,
            });
        }
    }
    debug_assert_eq!(ordered.len(), manifest.workload.len());
    debug_assert!(sequences.len() <= manifest.workload.len());
}

pub(super) fn validate_faults(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    let mut fault_ids = alloc::collections::BTreeSet::new();
    for fault in &manifest.faults {
        validate_identifier(crate::shared::FieldTag("fault-id"), &fault.fault_id, issues);
        validate_identifier(crate::shared::FieldTag("fault-target"), &fault.target, issues);
        validate_identifier(crate::shared::FieldTag("fault-observation"), &fault.expected_observation, issues);
        if !fault_ids.insert(fault.fault_id.clone()) {
            issues.push_item(WorldIssue::DuplicateFault(fault.fault_id.clone()));
        }
        if fault.direct_extension_state_mutation {
            issues.push_item(WorldIssue::DirectExtensionStateMutation(fault.fault_id.clone()));
        }
        if fault.resource_cost == 0 {
            issues.push_item(WorldIssue::ZeroFaultResourceCost(fault.fault_id.clone()));
        }
        let is_target_known = manifest.nodes.iter().any(|node| node.node_id == fault.target)
            || manifest.port_profiles.iter().any(|profile| profile.port_id == fault.target);
        if !is_target_known {
            issues.push_item(WorldIssue::FaultTargetUnknown(fault.target.clone()));
        }
        let Some(profile) = manifest.port_profiles.iter().find(|profile| profile.class == fault.boundary) else {
            issues.push_item(WorldIssue::FaultBoundaryMissing(fault.boundary));
            continue;
        };
        if !profile.declared_faults.contains(&fault.kind) {
            issues.push_item(WorldIssue::FaultNotDeclared {
                class: fault.boundary,
                kind: fault.kind,
            });
        }
    }
    debug_assert!(fault_ids.len() <= manifest.faults.len());
    debug_assert!(manifest.faults.is_empty() || !fault_ids.is_empty());
}

pub(super) fn validate_invariants(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    if manifest.invariants.is_empty() {
        issues.push_item(WorldIssue::EmptyCollection("invariants"));
    }
    let mut seen = alloc::collections::BTreeSet::new();
    for invariant in &manifest.invariants {
        if !seen.insert(invariant_order(invariant)) {
            issues.push_item(WorldIssue::DuplicateInvariant);
        }
        if let SimulationInvariant::ExtensionSemantic { invariant_id, .. } = invariant {
            validate_identifier(crate::shared::FieldTag("extension-invariant-id"), invariant_id, issues);
        }
    }
    validate_universal_invariants(manifest, issues);
    for service in [
        crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
        crate::fabric::ReferenceSystemKind::ReplicatedLog,
        crate::fabric::ReferenceSystemKind::DistributedScheduler,
    ] {
        if !manifest
            .invariants
            .iter()
            .any(|invariant| matches!(invariant, SimulationInvariant::ExtensionSemantic { service: actual, .. } if *actual == service))
        {
            issues.push_item(WorldIssue::MissingServiceInvariant(service));
        }
    }
    debug_assert!(seen.len() <= manifest.invariants.len());
    debug_assert!(manifest.invariants.is_empty() || !seen.is_empty());
}

pub(super) fn validate_claims(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    if manifest.claim_profile > SimulationClaimProfile::DeterministicWholeSystem {
        issues.push_item(WorldIssue::ClaimOverreach(manifest.claim_profile));
    }
    let mut non_claims = manifest.non_claims.clone();
    non_claims.sort();
    if non_claims.windows(2).any(|window| window[0] == window[1]) {
        issues.push_item(WorldIssue::DuplicateNonClaim);
    }
    for required in REQUIRED_SIMULATION_NON_CLAIMS {
        if !manifest.non_claims.contains(&required) {
            issues.push_item(WorldIssue::MissingNonClaim(required));
        }
    }
}

/// Evaluate a world's invariants.
///
/// Universal invariants read each observation. An extension-semantic invariant
/// is decided only by the independent protocol oracle's local safety result of
/// the same service and rule: a transition's own report never establishes it,
/// an unsupported rule fails, and an incomplete or failed result fails. A rule
/// whose service took no step is not evaluated and does not fail.
// r[impl molten.fabric_simulation.oracle_independence]
pub fn evaluate_invariants(
    invariants: &[SimulationInvariant],
    observations: &[SimulationObservation],
    protocol: &[crate::protocol_oracle::SafetyResult],
) -> Vec<InvariantResult> {
    invariants
        .iter()
        .map(|invariant| match invariant {
            SimulationInvariant::Universal(_) => {
                let failure = observations.iter().find(|observation| !observation_satisfies(invariant, observation));
                InvariantResult {
                    invariant: invariant.clone(),
                    passed: failure.is_none(),
                    first_failure_sequence: failure.map(|observation| observation.sequence),
                }
            }
            SimulationInvariant::ExtensionSemantic { service, invariant_id } => {
                let result = protocol.iter().find(|result| {
                    result.level == crate::protocol_oracle::SafetyLevel::Local
                        && result.service == service.as_str()
                        && result.rule == *invariant_id
                });
                let (passed, first_failure_sequence) = match result.map(|result| &result.verdict) {
                    Some(
                        crate::protocol_oracle::OracleVerdict::Pass
                        | crate::protocol_oracle::OracleVerdict::NotEvaluated,
                    ) => (true, None),
                    Some(crate::protocol_oracle::OracleVerdict::Fail(witness)) => (false, Some(witness.run_sequence)),
                    Some(crate::protocol_oracle::OracleVerdict::Incomplete) | None => (false, None),
                };
                InvariantResult {
                    invariant: invariant.clone(),
                    passed,
                    first_failure_sequence,
                }
            }
        })
        .collect()
}

// r[impl molten.fabric_simulation.claim_ladder]
pub fn evaluate_claim_promotion(
    current: SimulationClaimProfile,
    target: SimulationClaimProfile,
    evidence: &ClaimEvidence,
) -> ClaimPromotionDecision {
    let mut missing = Vec::new();
    if target < current || evidence.profile != target {
        missing.push("profile-specific-evidence");
    }
    if !valid_ref(&evidence.implementation_ref) {
        missing.push("implementation-identity");
    }
    if evidence.adapter_refs.is_empty() || evidence.adapter_refs.iter().any(|reference| !valid_ref(reference)) {
        missing.push("adapter-evidence");
    }
    if target >= SimulationClaimProfile::MultiProcessLive {
        require_optional_ref(&evidence.environment_ref, "environment-evidence", &mut missing);
        require_optional_ref(&evidence.lifecycle_ref, "lifecycle-evidence", &mut missing);
        require_optional_ref(&evidence.operator_ref, "operator-evidence", &mut missing);
    }
    if target >= SimulationClaimProfile::HostChaos {
        require_optional_ref(&evidence.fault_ref, "fault-evidence", &mut missing);
    }
    let decision = ClaimPromotionDecision {
        admitted: missing.is_empty(),
        target,
        missing_evidence: missing,
    };
    debug_assert_eq!(decision.admitted, decision.missing_evidence.is_empty());
    debug_assert_eq!(decision.target, target);
    decision
}

fn observation_satisfies(invariant: &SimulationInvariant, observation: &SimulationObservation) -> bool {
    match invariant {
        SimulationInvariant::Universal(UniversalInvariantKind::NoAmbientEffect) => !observation.ambient_effect,
        SimulationInvariant::Universal(UniversalInvariantKind::NoStaleGenerationMutation) => {
            !observation.stale_generation_mutation
        }
        SimulationInvariant::Universal(UniversalInvariantKind::NoResourceBoundBypass) => {
            !observation.resource_bound_bypass
        }
        SimulationInvariant::Universal(UniversalInvariantKind::NoPortStateMachineViolation) => {
            !observation.port_state_machine_violation
        }
        SimulationInvariant::Universal(UniversalInvariantKind::ValidCanonicalRefs) => {
            valid_ref(&observation.state_ref)
                && valid_ref(&observation.history_ref)
                && valid_ref(&observation.port_event_ref)
                && valid_ref(&observation.projection_ref)
        }
        SimulationInvariant::Universal(UniversalInvariantKind::CompleteTerminalCleanup) => {
            observation.terminal_cleanup_complete
        }
        SimulationInvariant::ExtensionSemantic { .. } => true,
    }
}

pub(super) fn invariant_order(invariant: &SimulationInvariant) -> (u8, String) {
    match invariant {
        SimulationInvariant::Universal(kind) => (0, kind.as_str().to_string()),
        SimulationInvariant::ExtensionSemantic { service, invariant_id } => {
            (1, format!("{}:{invariant_id}", service.as_str()))
        }
    }
}

fn service_kind_from_id(service_id: &str) -> Option<crate::fabric::ReferenceSystemKind> {
    if service_id.contains("transactional-key-value") {
        Some(crate::fabric::ReferenceSystemKind::TransactionalKeyValue)
    } else if service_id.contains("replicated-log") {
        Some(crate::fabric::ReferenceSystemKind::ReplicatedLog)
    } else if service_id.contains("distributed-scheduler") {
        Some(crate::fabric::ReferenceSystemKind::DistributedScheduler)
    } else {
        None
    }
}

fn require_optional_ref(value: &Option<String>, label: &'static str, missing: &mut impl VecSink<&'static str>) {
    if value.as_deref().is_none_or(|reference| !valid_ref(reference)) {
        missing.push_item(label);
    }
}

pub(super) fn validate_universal_invariants(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    for required in REQUIRED_UNIVERSAL_INVARIANTS {
        if !manifest.invariants.contains(&SimulationInvariant::Universal(required)) {
            issues.push_item(WorldIssue::MissingUniversalInvariant(required));
        }
    }
}
