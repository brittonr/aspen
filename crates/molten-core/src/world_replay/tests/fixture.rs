use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) const MEMBER_BYTES: u64 = 64;
pub(super) const EXPECTED_STEP_COUNT: usize = 2;

pub(crate) fn valid_request() -> PlaybackBlueprintRequest {
    let trace = valid_trace();
    let commits = valid_commits(&trace);
    let additional_requirements = vec![
        PlaybackClosureRequirement {
            object_ref: digest("content-manifest"),
            role: PlaybackPodMemberRole::ContentManifest,
        },
        PlaybackClosureRequirement {
            object_ref: digest("sealed-reproduction-bundle"),
            role: PlaybackPodMemberRole::SealedReproductionBundle,
        },
    ];
    let boundary = super::sealed::frozen_boundary(&trace);
    let capsule =
        valid_capsule(&trace, &commits, &super::sealed::with_boundary_closure(&additional_requirements, &boundary));
    debug_assert_eq!(trace.steps.len(), EXPECTED_STEP_COUNT);
    debug_assert_eq!(commits.len(), EXPECTED_STEP_COUNT.saturating_add(1));
    PlaybackBlueprintRequest {
        supported_profile_refs: vec![trace.profile.profile_ref.as_str().to_string()],
        trace,
        capsule,
        commits,
        additional_requirements,
        bounds: PlaybackBounds::default(),
        boundary,
    }
}

pub(super) fn matching_observations(request: &PlaybackBlueprintRequest) -> Vec<PlaybackTransitionObservation> {
    request
        .trace
        .steps
        .iter()
        .map(|step| {
            let closure = request
                .commits
                .iter()
                .find(|commit| commit.commit_ref == step.expected_successor)
                .expect("expected closure");
            PlaybackTransitionObservation {
                position: step.position,
                observed_parent: step.expected_parent.clone(),
                actual: PlaybackObservedCommit {
                    commit_ref: step.expected_successor.clone(),
                    roots: closure.roots.clone(),
                },
                field_differences: Vec::new(),
            }
        })
        .collect()
}

pub(super) fn replace_trace_member(capsule: &mut PlaybackPod, new_trace_ref: &str) {
    let member = capsule
        .members
        .iter_mut()
        .find(|member| member.roles.contains(&PlaybackPodMemberRole::Trace))
        .expect("trace member");
    member.object_ref = new_trace_ref.to_string();
    capsule.members.sort_by(|left, right| left.object_ref.cmp(&right.object_ref));
}

pub(super) fn root(kind: crate::world_commit::RootKind, label: &str) -> crate::world_commit::RevisionRootRef {
    crate::world_commit::RevisionRootRef::parse(kind, digest(label)).expect("root ref")
}

pub(super) fn commit_ref(label: &str) -> crate::world_commit::WorldCommitRef {
    crate::world_commit::WorldCommitRef::new(digest(label)).expect("commit ref")
}

pub(crate) fn digest(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn valid_trace() -> PlaybackTransitionTrail {
    let profile = PlaybackProfile {
        kind: PlaybackProfileKind::Logical,
        profile_ref: profile_ref("logical-profile"),
        cohort_ref: None,
        snapshot_descriptor_ref: None,
    };
    let initial_commit = commit_ref("initial");
    let first_successor = commit_ref("successor-one");
    let second_successor = commit_ref("successor-two");
    let mut trace = PlaybackTransitionTrail {
        schema: WORLD_TRANSITION_TRACE_SCHEMA.to_string(),
        trace_ref: placeholder_ref(),
        initial_commit: initial_commit.clone(),
        profile: profile.clone(),
        steps: vec![
            PlaybackTransitionStep {
                position: 0,
                expected_parent: initial_commit,
                input: transition_input("input-one"),
                profile_ref: profile.profile_ref.clone(),
                expected_successor: first_successor.clone(),
            },
            PlaybackTransitionStep {
                position: 1,
                expected_parent: first_successor,
                input: transition_input("input-two"),
                profile_ref: profile.profile_ref.clone(),
                expected_successor: second_successor,
            },
        ],
    };
    trace.trace_ref = identify_playback_transition_trace(&trace).expect("trace identity");
    debug_assert_eq!(trace.steps.len(), EXPECTED_STEP_COUNT);
    debug_assert!(valid_reference(&trace.trace_ref));
    trace
}

fn valid_commits(trace: &PlaybackTransitionTrail) -> Vec<PlaybackCommitClosure> {
    vec![
        PlaybackCommitClosure {
            commit_ref: trace.initial_commit.clone(),
            parents: Vec::new(),
            roots: vec![
                root(crate::world_commit::RootKind::Artifact, "artifact-initial"),
                root(crate::world_commit::RootKind::Schema, "schema"),
            ],
            canonical_identity_verified: true,
        },
        PlaybackCommitClosure {
            commit_ref: trace.steps[0].expected_successor.clone(),
            parents: vec![trace.steps[0].expected_parent.clone()],
            roots: vec![
                root(crate::world_commit::RootKind::Artifact, "artifact-one"),
                root(crate::world_commit::RootKind::Schema, "schema"),
            ],
            canonical_identity_verified: true,
        },
        PlaybackCommitClosure {
            commit_ref: trace.steps[1].expected_successor.clone(),
            parents: vec![trace.steps[1].expected_parent.clone()],
            roots: vec![
                root(crate::world_commit::RootKind::Artifact, "artifact-two"),
                root(crate::world_commit::RootKind::Schema, "schema"),
            ],
            canonical_identity_verified: true,
        },
    ]
}

fn valid_capsule(
    trace: &PlaybackTransitionTrail,
    commits: &[PlaybackCommitClosure],
    additional: &[PlaybackClosureRequirement],
) -> PlaybackPod {
    let requirements = required_playback_bundle(trace, commits, additional);
    let mut roles_by_ref = std::collections::BTreeMap::<String, Vec<PlaybackPodMemberRole>>::new();
    for requirement in requirements {
        roles_by_ref.entry(requirement.object_ref).or_default().push(requirement.role);
    }
    let members = roles_by_ref
        .into_iter()
        .map(|(object_ref, mut roles)| {
            roles.sort();
            roles.dedup();
            let codec = if roles.contains(&PlaybackPodMemberRole::ContentManifest) {
                PlaybackMemberCodec::ContentManifestV1
            } else if roles.contains(&PlaybackPodMemberRole::SealedReproductionBundle) {
                PlaybackMemberCodec::SealedReproductionBundleV1
            } else {
                PlaybackMemberCodec::CanonicalPreservesV1
            };
            PlaybackPodMember {
                object_ref,
                roles,
                codec,
                length_bytes: MEMBER_BYTES,
                protection: PlaybackMemberProtection::Public,
            }
        })
        .collect::<Vec<_>>();
    let mut capsule = PlaybackPod {
        schema: WORLD_REPLAY_CAPSULE_SCHEMA.to_string(),
        capsule_ref: placeholder_ref(),
        trace_ref: trace.trace_ref.clone(),
        profile: trace.profile.clone(),
        members,
        non_claims: playback_non_claims(),
    };
    capsule.capsule_ref = identify_playback_capsule(&capsule).expect("capsule identity");
    debug_assert!(!capsule.members.is_empty());
    debug_assert!(valid_reference(&capsule.capsule_ref));
    capsule
}

fn transition_input(label: &str) -> PlaybackTransitionInput {
    PlaybackTransitionInput {
        kind: PlaybackTransitionInputKind::Command,
        input_ref: digest(label),
        schema_ref: digest(&format!("{label}-schema")),
        length_bytes: MEMBER_BYTES,
    }
}

fn profile_ref(label: &str) -> crate::world_commit::SnapshotProfileRef {
    crate::world_commit::SnapshotProfileRef::new(digest(label)).expect("profile ref")
}

fn placeholder_ref() -> String {
    digest("placeholder")
}
