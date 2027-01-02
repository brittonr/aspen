use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const MINIMUM_POSITIVE_BOUND: u64 = 1;

pub(super) fn validate_world_identity(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    if manifest.schema != FABRIC_SIMULATION_WORLD_SCHEMA {
        issues.push_item(WorldIssue::SchemaMismatch);
    }
    validate_world_refs(manifest, issues);
    for ambient in &manifest.ambient_inputs {
        issues.push_item(WorldIssue::AmbientInput(ambient.clone()));
    }
}

fn validate_world_refs(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    for (field, value) in [
        ("runtime-ref", manifest.runtime_ref.as_str()),
        ("scheduler-input-ref", manifest.scheduler_input_ref.as_str()),
        ("entropy-input-ref", manifest.entropy_input_ref.as_str()),
        ("authority-ref", manifest.authority_ref.as_str()),
        ("policy-ref", manifest.policy_ref.as_str()),
        ("initial-durable-state-ref", manifest.initial_durable_state_ref.as_str()),
        ("resource-profile-ref", manifest.resource_profile_ref.as_str()),
        ("workload-ref", manifest.workload_ref.as_str()),
        ("fault-plan-ref", manifest.fault_plan_ref.as_str()),
        ("invariant-set-ref", manifest.invariant_set_ref.as_str()),
    ] {
        validate_ref(crate::shared::FieldTag(field), value, issues);
    }
}

pub(super) fn validate_bounds(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    validate_positive_bounds(&manifest.bounds, issues);
    for (field, actual, maximum) in [
        ("nodes", manifest.nodes.len(), MAX_WORLD_NODES),
        ("port-profiles", manifest.port_profiles.len(), MAX_WORLD_PORT_PROFILES),
        ("workload", manifest.workload.len(), MAX_WORLD_WORKLOAD_STEPS),
        ("faults", manifest.faults.len(), MAX_WORLD_FAULTS),
        ("invariants", manifest.invariants.len(), MAX_WORLD_INVARIANTS),
        ("non-claims", manifest.non_claims.len(), MAX_WORLD_NON_CLAIMS),
    ] {
        check_count(field, crate::shared::UsizeBound { actual, maximum }, issues);
    }
    check_u64_bound("workload-events", manifest.workload.len(), manifest.bounds.max_events, issues);
    check_u64_bound("fault-choice-count", manifest.faults.len(), manifest.bounds.max_choices, issues);
    validate_shrink_attempts_bound(&manifest.bounds, issues);
}

fn validate_shrink_attempts_bound(bounds: &SimulationBounds, issues: &mut impl VecSink<WorldIssue>) {
    if bounds.max_shrink_attempts > MAX_SHRINK_ATTEMPTS {
        issues.push_item(WorldIssue::StructuralBoundExceeded {
            field: "max-shrink-attempts",
            actual: bounds.max_shrink_attempts,
            maximum: MAX_SHRINK_ATTEMPTS,
        });
    }
}

fn validate_positive_bounds(bounds: &SimulationBounds, issues: &mut impl VecSink<WorldIssue>) {
    for (field, value) in [
        ("max-choices", bounds.max_choices),
        ("max-events", bounds.max_events),
        ("max-virtual-ticks", bounds.max_virtual_ticks),
        ("max-trace-bytes", bounds.max_trace_bytes),
        ("max-resource-units", bounds.max_resource_units),
        ("max-shrink-attempts", bounds.max_shrink_attempts),
    ] {
        if value < MINIMUM_POSITIVE_BOUND {
            issues.push_item(WorldIssue::Unbounded(field));
        }
    }
}

fn check_u64_bound(field: &'static str, count: usize, maximum: u64, issues: &mut impl VecSink<WorldIssue>) {
    if let Ok(actual) = u64::try_from(count) {
        if actual > maximum {
            issues.push_item(WorldIssue::StructuralBoundExceeded { field, actual, maximum });
        }
    } else {
        issues.push_item(WorldIssue::StructuralBoundExceeded {
            field,
            actual: maximum.saturating_add(1),
            maximum,
        });
    }
}

pub(super) fn validate_nodes(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    if manifest.nodes.is_empty() {
        issues.push_item(WorldIssue::EmptyCollection("nodes"));
    }
    let mut node_ids = alloc::collections::BTreeSet::new();
    for node in &manifest.nodes {
        for (field, value) in [
            ("node-id", node.node_id.as_str()),
            ("extension-id", node.extension_id.as_str()),
            ("service-id", node.service_id.as_str()),
        ] {
            validate_identifier(crate::shared::FieldTag(field), value, issues);
        }
        for (field, value) in [
            ("initial-state-ref", node.initial_state_ref.as_str()),
            ("membership-view-ref", node.membership_view_ref.as_str()),
            ("placement-ref", node.placement_ref.as_str()),
            ("consistency-profile-ref", node.consistency_profile_ref.as_str()),
        ] {
            validate_ref(crate::shared::FieldTag(field), value, issues);
        }
        validate_engine_identity(&node.same_core.simulation, issues);
        validate_engine_identity(&node.same_core.live, issues);
        validate_same_engine(node, issues);
        if node.generation == 0 {
            issues.push_item(WorldIssue::ZeroGeneration(node.node_id.clone()));
        }
        if !node_ids.insert(node.node_id.clone()) {
            issues.push_item(WorldIssue::DuplicateNode(node.node_id.clone()));
        }
        if node.required_port_classes.is_empty() {
            issues.push_item(WorldIssue::EmptyCollection("node-required-port-classes"));
        }
        let mut classes = node.required_port_classes.clone();
        classes.sort();
        if classes.windows(2).any(|window| window[0] == window[1]) {
            issues.push_item(WorldIssue::DuplicatePortClass(classes[0]));
        }
    }
    debug_assert!(node_ids.len() <= manifest.nodes.len());
    debug_assert!(manifest.nodes.is_empty() || !node_ids.is_empty());
}

pub(super) fn validate_ports(manifest: &SimulatedWorldManifest, issues: &mut impl VecSink<WorldIssue>) {
    if manifest.port_profiles.is_empty() {
        issues.push_item(WorldIssue::EmptyCollection("port-profiles"));
    }
    let mut classes = alloc::collections::BTreeSet::new();
    for profile in &manifest.port_profiles {
        for (field, value) in [
            ("port-id", profile.port_id.as_str()),
            ("port-version", profile.version.as_str()),
            ("implementation-profile", profile.implementation_profile.as_str()),
            ("command-schema-ref", profile.command_schema_ref.as_str()),
            ("event-schema-ref", profile.event_schema_ref.as_str()),
        ] {
            validate_identifier(crate::shared::FieldTag(field), value, issues);
        }
        validate_ref(crate::shared::FieldTag("port-descriptor-ref"), &profile.descriptor_ref, issues);
        if !classes.insert(profile.class) {
            issues.push_item(WorldIssue::DuplicatePortClass(profile.class));
        }
        if !profile.deterministic {
            issues.push_item(WorldIssue::NonDeterministicPort(profile.class));
        }
    }
    for required in REQUIRED_SIMULATION_PORT_CLASSES {
        if !classes.contains(&required) {
            issues.push_item(WorldIssue::MissingPortClass(required));
        }
    }
    for node in &manifest.nodes {
        for required in &node.required_port_classes {
            if !classes.contains(required) {
                issues.push_item(WorldIssue::NodeRequiresMissingPort {
                    node_id: node.node_id.clone(),
                    class: *required,
                });
            }
        }
    }
    debug_assert!(classes.len() <= manifest.port_profiles.len());
    debug_assert!(manifest.port_profiles.is_empty() || !classes.is_empty());
}

fn validate_same_engine(node: &SimulatedNode, issues: &mut impl VecSink<WorldIssue>) {
    let (simulation, live) = (&node.same_core.simulation, &node.same_core.live);
    for (field, matches) in [
        ("implementation-ref", simulation.implementation_ref == live.implementation_ref),
        ("manifest-ref", simulation.manifest_ref == live.manifest_ref),
        ("callback-dispatcher-ref", simulation.callback_dispatcher_ref == live.callback_dispatcher_ref),
        ("protocol-core-ref", simulation.protocol_core_ref == live.protocol_core_ref),
        ("state-machine-ref", simulation.state_machine_ref == live.state_machine_ref),
        ("schema-set-ref", simulation.schema_set_ref == live.schema_set_ref),
        ("port-contract-set-ref", simulation.port_contract_set_ref == live.port_contract_set_ref),
    ] {
        if !matches {
            issues.push_item(WorldIssue::SameCoreMismatch {
                node_id: node.node_id.clone(),
                field,
            });
        }
    }
}

fn validate_engine_identity(identity: &ExtensionEngineIdentity, issues: &mut impl VecSink<WorldIssue>) {
    for (field, value) in [
        ("implementation-ref", identity.implementation_ref.as_str()),
        ("manifest-ref", identity.manifest_ref.as_str()),
        ("callback-dispatcher-ref", identity.callback_dispatcher_ref.as_str()),
        ("protocol-core-ref", identity.protocol_core_ref.as_str()),
        ("state-machine-ref", identity.state_machine_ref.as_str()),
        ("schema-set-ref", identity.schema_set_ref.as_str()),
        ("port-contract-set-ref", identity.port_contract_set_ref.as_str()),
    ] {
        validate_ref(crate::shared::FieldTag(field), value, issues);
    }
}

fn check_count(field: &'static str, bound: crate::shared::UsizeBound, issues: &mut impl VecSink<WorldIssue>) {
    if bound.actual > bound.maximum {
        issues.push_item(WorldIssue::TooManyItems {
            field,
            actual: bound.actual,
            maximum: bound.maximum,
        });
    }
}

pub(super) fn validate_ref(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<WorldIssue>) {
    if !valid_ref(value) {
        issues.push_item(WorldIssue::MalformedRef {
            field: field.0,
            value: value.to_string(),
        });
    }
}

// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
pub(crate) fn valid_ref(value: &str) -> bool {
    crate::shared::is_canonical_blake3_ref(value)
}

pub(super) fn validate_identifier(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<WorldIssue>) {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_WORLD_IDENTIFIER_BYTES
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | ':' | '-' | '_' | '/'));
    if !is_valid {
        issues.push_item(WorldIssue::MalformedIdentifier {
            field: field.0,
            value: value.to_string(),
        });
    }
}
