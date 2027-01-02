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

use scale::*;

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

struct LabelSpec<'a> {
    key: &'a str,
    value: &'a str,
    authority: LabelAuthority,
    evidence_label: &'a str,
}

fn label(spec: LabelSpec<'_>) -> NodeLabel {
    NodeLabel {
        key: spec.key.to_string(),
        value: spec.value.to_string(),
        authority: spec.authority,
        evidence_ref: test_ref(spec.evidence_label),
    }
}

struct DescriptorSpec<'a> {
    node_id: &'a str,
    zone: &'a str,
    descriptor_label: &'a str,
}

fn descriptor(spec: DescriptorSpec<'_>) -> NodeDescriptor {
    let DescriptorSpec {
        node_id,
        zone,
        descriptor_label,
    } = spec;
    NodeDescriptor {
        schema: NODE_DESCRIPTOR_SCHEMA.to_string(),
        node_id: node_id.to_string(),
        descriptor_ref: test_ref(descriptor_label),
        compatibility_ref: test_ref("compatibility-v1"),
        labels: vec![
            label(LabelSpec {
                key: "region",
                value: "east",
                authority: LabelAuthority::OperatorDeclared,
                evidence_label: &format!("{descriptor_label}-region"),
            }),
            label(LabelSpec {
                key: "zone",
                value: zone,
                authority: LabelAuthority::Authoritative,
                evidence_label: &format!("{descriptor_label}-zone"),
            }),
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
        descriptor(DescriptorSpec {
            node_id: "node-a",
            zone: "zone-a",
            descriptor_label: "descriptor-node-a",
        }),
        descriptor(DescriptorSpec {
            node_id: "node-b",
            zone: "zone-b",
            descriptor_label: "descriptor-node-b",
        }),
        descriptor(DescriptorSpec {
            node_id: "node-c",
            zone: "zone-a",
            descriptor_label: "descriptor-node-c",
        }),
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

struct ObservationSpec<'a> {
    node_id: &'a str,
    class: FailureObservationClass,
    event_label: &'a str,
}

fn observation(spec: ObservationSpec<'_>) -> FailureObservation {
    FailureObservation {
        schema: FAILURE_OBSERVATION_SCHEMA.to_string(),
        subject_node_id: spec.node_id.to_string(),
        detector_profile_ref: test_ref("failure-detector-profile"),
        class: spec.class,
        observed_at_ticks: OBSERVED_AT,
        valid_until_ticks: VALID_UNTIL,
        confidence_basis_points: HIGH_CONFIDENCE,
        supporting_event_refs: vec![test_ref(spec.event_label)],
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
