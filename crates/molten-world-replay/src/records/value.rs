use molten_core::world_replay::*;

use super::support::*;

// r[impl molten.world_replay.transition_chain]
pub fn canonical_transition_trace(
    trace: &PlaybackTransitionTrail,
) -> molten_node_host::error::Result<super::CanonicalPlaybackEntry> {
    core_issues(validate_playback_transition_trail(trace, &wire_bounds()))?;
    canonical(
        CanonicalKind {
            identity_kind: "transition-trace",
            record_kind: super::WORLD_TRANSITION_TRACE_RECORD,
        },
        record(super::WORLD_TRANSITION_TRACE_RECORD, vec![
            string(&trace.schema),
            field("trace-ref", string(&trace.trace_ref)),
            field("initial-commit", string(trace.initial_commit.as_str())),
            encode_profile(&trace.profile),
            field("steps", sequence(trace.steps.iter().map(encode_transition_step).collect())),
        ]),
    )
}

// r[impl molten.world_replay.capsule]
pub fn canonical_playback_capsule(
    capsule: &PlaybackPod,
) -> molten_node_host::error::Result<super::CanonicalPlaybackEntry> {
    core_issues(validate_playback_pod(capsule, &wire_bounds()))?;
    canonical(
        CanonicalKind {
            identity_kind: "capsule",
            record_kind: super::WORLD_REPLAY_CAPSULE_RECORD,
        },
        record(super::WORLD_REPLAY_CAPSULE_RECORD, vec![
            string(&capsule.schema),
            field("capsule-ref", string(&capsule.capsule_ref)),
            field("trace-ref", string(&capsule.trace_ref)),
            encode_profile(&capsule.profile),
            field("members", sequence(capsule.members.iter().map(encode_capsule_member).collect())),
            non_claims_value(&capsule.non_claims),
        ]),
    )
}

pub fn canonical_playback_plan(
    plan: &PlaybackBlueprint,
) -> molten_node_host::error::Result<super::CanonicalPlaybackEntry> {
    core_issues(validate_playback_plan(plan))?;
    debug_assert_eq!(plan.schema, WORLD_REPLAY_PLAN_SCHEMA);
    debug_assert!(!plan.plan_ref.is_empty());
    canonical(
        CanonicalKind {
            identity_kind: "plan",
            record_kind: super::WORLD_REPLAY_PLAN_RECORD,
        },
        record(super::WORLD_REPLAY_PLAN_RECORD, vec![
            string(&plan.schema),
            field("plan-ref", string(&plan.plan_ref)),
            field("trace-ref", string(&plan.trace_ref)),
            field("capsule-ref", string(&plan.capsule_ref)),
            encode_profile(&plan.profile),
            field("inventory-ref", string(&plan.inventory_ref)),
            field("ledger-ref", string(&plan.ledger_ref)),
            field("operations", sequence(plan.operations.iter().map(encode_operation).collect())),
            field("current-admission-required", boolean(plan.current_admission_required)),
            non_claims_value(&plan.non_claims),
        ]),
    )
}

// r[impl molten.world_replay.divergence]
pub fn canonical_playback_divergence(
    divergence: &PlaybackDivergence,
) -> molten_node_host::error::Result<super::CanonicalPlaybackEntry> {
    let identity = identify_playback_divergence(divergence).map_err(core_issue)?;
    if divergence.schema != WORLD_REPLAY_DIVERGENCE_SCHEMA || divergence.divergence_ref != identity {
        return Err(molten_node_host::error::Failure::invalid_harness("world replay divergence identity is invalid"));
    }
    debug_assert_eq!(divergence.schema, WORLD_REPLAY_DIVERGENCE_SCHEMA);
    debug_assert_eq!(divergence.divergence_ref, identity);
    canonical(
        CanonicalKind {
            identity_kind: "divergence",
            record_kind: super::WORLD_REPLAY_DIVERGENCE_RECORD,
        },
        record(super::WORLD_REPLAY_DIVERGENCE_RECORD, vec![
            string(&divergence.schema),
            field("divergence-ref", string(&divergence.divergence_ref)),
            field("kind", string(divergence.kind.as_str())),
            field("position", number(divergence.position)),
            field("expected-parent", string(divergence.expected_parent.as_str())),
            field(
                "observed-parent",
                optional_ref(
                    divergence.observed_parent.as_ref().map(molten_core::world_commit::WorldCommitRef::as_str),
                ),
            ),
            field("expected-commit", string(divergence.expected_commit.as_str())),
            field(
                "actual-commit",
                optional_ref(divergence.actual_commit.as_ref().map(molten_core::world_commit::WorldCommitRef::as_str)),
            ),
            field(
                "root-kind",
                divergence
                    .root_kind
                    .map_or_else(|| record("none", Vec::new()), |kind| record("some", vec![string(kind.as_str())])),
            ),
            field("field-path", sequence(divergence.field_path.iter().map(string).collect())),
        ]),
    )
}

fn wire_bounds() -> PlaybackBounds {
    PlaybackBounds {
        max_steps: MAX_WORLD_REPLAY_STEPS,
        max_members: MAX_WORLD_REPLAY_MEMBERS,
        max_member_bytes: MAX_WORLD_REPLAY_MEMBER_BYTES,
        max_total_bytes: MAX_WORLD_REPLAY_TOTAL_BYTES,
        max_field_path_segments: MAX_WORLD_REPLAY_FIELD_PATH_SEGMENTS,
        max_field_segment_bytes: MAX_WORLD_REPLAY_FIELD_SEGMENT_BYTES,
        max_diagnostics: MAX_WORLD_REPLAY_DIAGNOSTICS,
    }
}

fn encode_transition_step(step: &PlaybackTransitionStep) -> preserves::IOValue {
    record("transition-step", vec![
        field("position", number(step.position)),
        field("expected-parent", string(step.expected_parent.as_str())),
        field("input-kind", string(step.input.kind.as_str())),
        field("input-ref", string(&step.input.input_ref)),
        field("input-schema-ref", string(&step.input.schema_ref)),
        field("input-byte-length", number(step.input.length_bytes)),
        field("profile-ref", string(step.profile_ref.as_str())),
        field("expected-successor", string(step.expected_successor.as_str())),
    ])
}

pub(super) fn encode_profile(profile: &PlaybackProfile) -> preserves::IOValue {
    record("profile", vec![
        field("kind", string(profile.kind.as_str())),
        field("profile-ref", string(profile.profile_ref.as_str())),
        field(
            "cohort-ref",
            optional_ref(profile.cohort_ref.as_ref().map(molten_core::world_commit::SnapshotCohortRef::as_str)),
        ),
        field("snapshot-descriptor-ref", optional_ref(profile.snapshot_descriptor_ref.as_deref())),
    ])
}

fn encode_capsule_member(member: &PlaybackPodMember) -> preserves::IOValue {
    let protection = match &member.protection {
        PlaybackMemberProtection::Public => record("public", Vec::new()),
        PlaybackMemberProtection::Ciphertext { descriptor_ref } => record("ciphertext", vec![string(descriptor_ref)]),
    };
    record("capsule-member", vec![
        field("object-ref", string(&member.object_ref)),
        field("roles", sequence(member.roles.iter().map(|role| string(role.label())).collect())),
        field("codec", string(member.codec.as_str())),
        field("byte-length", number(member.length_bytes)),
        field("protection", protection),
    ])
}

fn encode_operation(operation: &PlaybackOperation) -> preserves::IOValue {
    record("replay-operation", vec![
        field("kind", string(operation.kind.as_str())),
        field(
            "position",
            operation
                .position
                .map_or_else(|| record("none", Vec::new()), |position| record("some", vec![number(position)])),
        ),
        field("subject-ref", string(&operation.subject_ref)),
    ])
}
