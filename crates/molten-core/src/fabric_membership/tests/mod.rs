use std::hash::Hasher;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod custody;
mod duties;
mod intake;
mod quorum;
mod scale;
mod triage;

const SYNTHETIC_REF_CHUNK_HEX_CHARS: usize = 16;
const SYNTHETIC_REF_CHUNK_REPETITIONS: usize = 4;
const NOW: u64 = 100;
const OBSERVED_AT: u64 = 90;
const VALID_UNTIL: u64 = 110;
const MAX_AGE: u64 = 20;
const VIEW_EPOCH: u64 = 7;
const SERVICE_GENERATION: u64 = 3;
const ASSIGNMENT_EPOCH: u64 = 11;
const SUCCESSOR_EPOCH: u64 = 12;
const FENCING_TOKEN: u64 = 41;
const SUCCESSOR_TOKEN: u64 = 42;
const CPU_CAPACITY: u64 = 2_000;
const MEMORY_CAPACITY: u64 = 8_000;
const STORAGE_CAPACITY: u64 = 16_000;
const CPU_REQUEST: u64 = 500;
const MEMORY_REQUEST: u64 = 1_000;
const STORAGE_REQUEST: u64 = 2_000;
const REPLICA_COUNT: u32 = 2;
const PREFERENCE_WEIGHT: u32 = 10;
const HIGH_CONFIDENCE: u16 = 9_000;
const GRACE_DEADLINE: u64 = 120;
const AFTER_GRACE: u64 = 121;

fn test_ref(label: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(label, &mut hasher);
    let digest = hasher.finish();
    let chunk = format!("{digest:0width$x}", width = SYNTHETIC_REF_CHUNK_HEX_CHARS);
    format!("blake3:{}", chunk.repeat(SYNTHETIC_REF_CHUNK_REPETITIONS))
}

fn profile(kind: MembershipProviderKind) -> MembershipSourceProfile {
    MembershipSourceProfile {
        schema: MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_string(),
        profile_id: "membership-profile-v1".to_string(),
        profile_ref: test_ref("membership-profile"),
        provider_kind: kind,
        authority_strength: MembershipAuthorityStrength::OperatorDeclared,
        authority_scope: "cluster-a".to_string(),
        max_view_age_ticks: MAX_AGE,
        non_claims: REQUIRED_MEMBERSHIP_NON_CLAIMS.to_vec(),
    }
}

fn label(key: &str, value: &str, authority: LabelAuthority, evidence_label: &str) -> NodeLabel {
    NodeLabel {
        key: key.to_string(),
        value: value.to_string(),
        authority,
        evidence_ref: test_ref(evidence_label),
    }
}

fn descriptor(node_id: &str, zone: &str, descriptor_label: &str) -> NodeDescriptor {
    NodeDescriptor {
        schema: NODE_DESCRIPTOR_SCHEMA.to_string(),
        node_id: node_id.to_string(),
        descriptor_ref: test_ref(descriptor_label),
        compatibility_ref: test_ref("compatibility-v1"),
        labels: vec![
            label("region", "east", LabelAuthority::OperatorDeclared, &format!("{descriptor_label}-region")),
            label("zone", zone, LabelAuthority::Authoritative, &format!("{descriptor_label}-zone")),
        ],
        runtime_features: vec!["system-extension-v1".to_string()],
        capacity: ResourceAmount {
            cpu_millis: CPU_CAPACITY,
            memory_bytes: MEMORY_CAPACITY,
            storage_bytes: STORAGE_CAPACITY,
        },
    }
}

fn descriptors() -> Vec<NodeDescriptor> {
    vec![
        descriptor("node-a", "zone-a", "descriptor-node-a"),
        descriptor("node-b", "zone-b", "descriptor-node-b"),
        descriptor("node-c", "zone-a", "descriptor-node-c"),
    ]
}

fn view(profile: &MembershipSourceProfile, descriptors: &[NodeDescriptor]) -> MembershipView {
    MembershipView {
        schema: MEMBERSHIP_VIEW_SCHEMA.to_string(),
        view_id: "view-a".to_string(),
        epoch: VIEW_EPOCH,
        source_profile_ref: profile.profile_ref.clone(),
        source_evidence_ref: test_ref("membership-source-evidence"),
        authority_ref: test_ref("membership-authority"),
        eligibility_policy_ref: test_ref("membership-eligibility-policy"),
        observed_at_ticks: OBSERVED_AT,
        valid_until_ticks: VALID_UNTIL,
        members: descriptors
            .iter()
            .map(|descriptor| MembershipMember {
                node_id: descriptor.node_id.clone(),
                descriptor_ref: descriptor.descriptor_ref.clone(),
                eligibility_ref: test_ref(&format!("eligibility-{}", descriptor.node_id)),
            })
            .collect(),
    }
}

fn admitted() -> AdmittedMembershipView {
    let profile = profile(MembershipProviderKind::Static);
    let descriptors = descriptors();
    let view = view(&profile, &descriptors);
    validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("admitted membership view")
}

fn detector_profile() -> FailureDetectorProfile {
    FailureDetectorProfile {
        profile_id: "detector-v1".to_string(),
        profile_ref: test_ref("failure-detector-profile"),
        time_basis_ref: test_ref("failure-detector-time-basis"),
        max_observation_age_ticks: MAX_AGE,
        non_claims: REQUIRED_FAILURE_NON_CLAIMS.to_vec(),
    }
}

fn observation(node_id: &str, class: FailureObservationClass, event_label: &str) -> FailureObservation {
    FailureObservation {
        schema: FAILURE_OBSERVATION_SCHEMA.to_string(),
        subject_node_id: node_id.to_string(),
        detector_profile_ref: test_ref("failure-detector-profile"),
        class,
        observed_at_ticks: OBSERVED_AT,
        valid_until_ticks: VALID_UNTIL,
        confidence_basis_points: HIGH_CONFIDENCE,
        supporting_event_refs: vec![test_ref(event_label)],
    }
}

fn requirements() -> RoleRequirements {
    RoleRequirements {
        extension_id: "extension-a".to_string(),
        service_id: "service-a".to_string(),
        role_kind: "replica".to_string(),
        replica_count: REPLICA_COUNT,
        per_replica: ResourceAmount {
            cpu_millis: CPU_REQUEST,
            memory_bytes: MEMORY_REQUEST,
            storage_bytes: STORAGE_REQUEST,
        },
        required_features: vec!["system-extension-v1".to_string()],
        required_labels: vec![HardLabelConstraint {
            key: "region".to_string(),
            value: Some("east".to_string()),
            minimum_authority: LabelAuthority::OperatorDeclared,
        }],
        preferred_labels: vec![PreferredLabel {
            key: "zone".to_string(),
            value: "zone-b".to_string(),
            minimum_authority: LabelAuthority::Authoritative,
            weight: PREFERENCE_WEIGHT,
        }],
        anti_affinity_label_keys: vec!["zone".to_string()],
        distinct_nodes: true,
        avoid_suspected: true,
        allow_degraded: false,
        policy_ref: test_ref("placement-policy"),
    }
}

fn placement_request() -> PlacementRequest {
    PlacementRequest {
        requirements: requirements(),
        current_assignments: Vec::new(),
        current_reservations: Vec::new(),
        failure_observations: Vec::new(),
        detector_profiles: vec![detector_profile()],
        tie_break_order: vec!["node-b".to_string(), "node-a".to_string(), "node-c".to_string()],
        conflicting_view_refs: Vec::new(),
        now_ticks: NOW,
    }
}

fn proposal(predecessor: bool) -> AssignmentProposal {
    AssignmentProposal {
        assignment_id: if predecessor { "assignment-b" } else { "assignment-a" }.to_string(),
        extension_id: "extension-a".to_string(),
        service_id: "service-a".to_string(),
        role_id: "replica-0".to_string(),
        role_kind: "replica".to_string(),
        node_id: if predecessor { "node-b" } else { "node-a" }.to_string(),
        service_generation: SERVICE_GENERATION,
        assignment_epoch: if predecessor { SUCCESSOR_EPOCH } else { ASSIGNMENT_EPOCH },
        fencing_token: if predecessor { SUCCESSOR_TOKEN } else { FENCING_TOKEN },
        fencing_profile_ref: test_ref("fencing-profile"),
        resource_reservation_ref: test_ref("resource-reservation"),
        placement_plan_ref: test_ref("placement-plan"),
        authority_ref: test_ref("assignment-authority"),
        durable_state_ref: Some(test_ref("assignment-durable-state")),
        predecessor_assignment_ref: predecessor.then(|| test_ref("predecessor-assignment")),
        predecessor_epoch: predecessor.then_some(ASSIGNMENT_EPOCH),
    }
}

fn command(assignment: &RoleAssignment, kind: AssignmentCommandKind, transition_label: &str) -> AssignmentCommand {
    AssignmentCommand {
        kind,
        assignment_id: assignment.assignment_id.clone(),
        service_generation: assignment.service_generation,
        assignment_epoch: assignment.assignment_epoch,
        fencing_token: assignment.fencing_token,
        transition_ref: test_ref(transition_label),
        uncertain_old_owner: false,
    }
}

fn active_assignment() -> RoleAssignment {
    let mut assignment = propose_assignment(&proposal(false)).expect("proposal");
    for (kind, transition_label) in [
        (AssignmentCommandKind::Reserve, "reserve"),
        (AssignmentCommandKind::Assign, "assign"),
        (AssignmentCommandKind::Acknowledge, "acknowledge"),
        (AssignmentCommandKind::Activate, "activate"),
    ] {
        assignment = apply_assignment_command(&assignment, &command(&assignment, kind, transition_label))
            .expect("valid assignment transition")
            .next;
    }
    assignment
}

fn admitted_with_nodes_zones(nodes: usize, zones: usize) -> AdmittedMembershipView {
    let profile = profile(MembershipProviderKind::Static);
    let descriptors: Vec<NodeDescriptor> = (0..nodes)
        .map(|i| {
            let zone = i.checked_rem(zones).expect("at least one zone");
            descriptor(&format!("node-{:04}", i), &format!("zone-{}", zone), &format!("descriptor-node-{:04}", i))
        })
        .collect();
    let view = view(&profile, &descriptors);
    validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("admitted membership view")
}

fn placement_request_with(admitted: &AdmittedMembershipView, replicas: u32) -> PlacementRequest {
    PlacementRequest {
        requirements: RoleRequirements {
            extension_id: "extension-a".to_string(),
            service_id: "service-a".to_string(),
            role_kind: "replica".to_string(),
            replica_count: replicas,
            per_replica: ResourceAmount {
                cpu_millis: CPU_REQUEST,
                memory_bytes: MEMORY_REQUEST,
                storage_bytes: STORAGE_REQUEST,
            },
            required_features: vec!["system-extension-v1".to_string()],
            required_labels: vec![HardLabelConstraint {
                key: "region".to_string(),
                value: Some("east".to_string()),
                minimum_authority: LabelAuthority::OperatorDeclared,
            }],
            preferred_labels: Vec::new(),
            anti_affinity_label_keys: vec!["zone".to_string()],
            distinct_nodes: true,
            avoid_suspected: true,
            allow_degraded: false,
            policy_ref: test_ref("placement-policy"),
        },
        current_assignments: Vec::new(),
        current_reservations: Vec::new(),
        failure_observations: Vec::new(),
        detector_profiles: vec![detector_profile()],
        tie_break_order: admitted.view.members.iter().map(|member| member.node_id.clone()).collect(),
        conflicting_view_refs: Vec::new(),
        now_ticks: NOW,
    }
}
