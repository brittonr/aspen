use molten_core::world_commit::*;
use molten_core::world_replay::*;

use super::super::*;

pub(super) const MEMBER_BYTES: u64 = 8;
pub(super) const EXPECTED_TRANSITIONS: usize = 2;
pub(super) const ADMISSION_GENERATION: u64 = 7;

pub(super) struct Harness {
    pub request: PlaybackBlueprintRequest,
    pub commits: Vec<molten_world_commit_merge::world_commit::CanonicalRevision>,
}

pub(super) fn harness(kind: PlaybackProfileKind) -> Harness {
    let profile_ref = SnapshotProfileRef::new(digest("replay-profile")).expect("profile ref");
    let cohort_ref = (kind == PlaybackProfileKind::Opaque)
        .then(|| SnapshotCohortRef::new(digest("opaque-cohort")).expect("cohort ref"));
    let snapshot_kind = match kind {
        PlaybackProfileKind::Logical => SnapshotProfileKind::Logical,
        PlaybackProfileKind::Opaque => SnapshotProfileKind::Opaque,
    };
    let snapshot_profile = SnapshotProfile {
        kind: snapshot_kind,
        profile_ref: profile_ref.clone(),
        cohort_ref: cohort_ref.clone(),
    };
    let initial = canonical_commit(&snapshot_profile, Vec::new(), "initial");
    let successor_one = canonical_commit(&snapshot_profile, vec![initial.commit_ref.clone()], "successor-one");
    let successor_two = canonical_commit(&snapshot_profile, vec![successor_one.commit_ref.clone()], "successor-two");
    let replay_profile = PlaybackProfile {
        kind,
        profile_ref: profile_ref.clone(),
        cohort_ref,
        snapshot_descriptor_ref: (kind == PlaybackProfileKind::Opaque).then(|| digest("snapshot-descriptor")),
    };
    let mut trace = transition_trace(replay_profile.clone(), &initial, &successor_one, &successor_two);
    trace.trace_ref = identify_playback_transition_trace(&trace).expect("trace identity");
    let commits = vec![initial, successor_one, successor_two];
    let closures = commits
        .iter()
        .map(|commit| PlaybackCommitClosure {
            commit_ref: commit.commit_ref.clone(),
            parents: commit.core.parents.clone(),
            roots: commit.core.roots.clone(),
            canonical_identity_verified: true,
        })
        .collect::<Vec<_>>();
    let additional_requirements = additional_requirements();
    let boundary = super::sealed::fixture_boundary(&trace);
    let mut requirements = required_playback_bundle(&trace, &closures, &additional_requirements);
    requirements.extend(required_playback_boundary_bundle(&boundary));
    requirements.sort();
    requirements.dedup();
    let members = capsule_members(requirements);
    let mut capsule = PlaybackPod {
        schema: WORLD_REPLAY_CAPSULE_SCHEMA.to_string(),
        capsule_ref: placeholder_ref(),
        trace_ref: trace.trace_ref.clone(),
        profile: replay_profile,
        members,
        non_claims: playback_non_claims(),
    };
    capsule.capsule_ref = identify_playback_capsule(&capsule).expect("capsule identity");
    assert_eq!(commits.len(), 3);
    assert!(!capsule.members.is_empty());
    Harness {
        request: PlaybackBlueprintRequest {
            supported_profile_refs: vec![capsule.profile.profile_ref.as_str().to_string()],
            trace,
            capsule,
            commits: closures,
            additional_requirements,
            bounds: PlaybackBounds::default(),
            boundary,
        },
        commits,
    }
}

pub(super) fn payloads(capsule: &PlaybackPod) -> Vec<PlaybackMemberPayload> {
    let member_len = usize::try_from(MEMBER_BYTES).expect("fixture member length");
    capsule
        .members
        .iter()
        .map(|member| PlaybackMemberPayload {
            object_ref: member.object_ref.clone(),
            bytes: vec![0; member_len],
        })
        .collect()
}

pub(super) fn dependency_refs() -> Vec<String> {
    vec![digest("molten"), digest("chaoscontrol"), digest("valence")]
}

pub(super) fn digest(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn placeholder_ref() -> String {
    digest("placeholder")
}

fn canonical_commit(
    profile: &SnapshotProfile,
    parents: Vec<WorldCommitRef>,
    label: &str,
) -> molten_world_commit_merge::world_commit::CanonicalRevision {
    let roots = profile
        .kind
        .required_roots()
        .iter()
        .map(|kind| RevisionRootRef::parse(*kind, digest(&format!("{label}-{}", kind.as_str()))).expect("root"))
        .collect();
    molten_world_commit_merge::world_commit::canonical_revision(
        &RevisionBase {
            version: RevisionVersion::V1,
            profile: profile.clone(),
            parents,
            roots,
            completeness: CompletenessClaim::for_profile(profile.kind),
        },
        &RevisionBounds::default(),
    )
    .expect("canonical commit")
}

fn transition_trace(
    profile: PlaybackProfile,
    initial: &molten_world_commit_merge::world_commit::CanonicalRevision,
    first: &molten_world_commit_merge::world_commit::CanonicalRevision,
    second: &molten_world_commit_merge::world_commit::CanonicalRevision,
) -> PlaybackTransitionTrail {
    PlaybackTransitionTrail {
        schema: WORLD_TRANSITION_TRACE_SCHEMA.to_string(),
        trace_ref: placeholder_ref(),
        initial_commit: initial.commit_ref.clone(),
        profile: profile.clone(),
        steps: vec![
            PlaybackTransitionStep {
                position: 0,
                expected_parent: initial.commit_ref.clone(),
                input: transition_input("input-one"),
                profile_ref: profile.profile_ref.clone(),
                expected_successor: first.commit_ref.clone(),
            },
            PlaybackTransitionStep {
                position: 1,
                expected_parent: first.commit_ref.clone(),
                input: transition_input("input-two"),
                profile_ref: profile.profile_ref,
                expected_successor: second.commit_ref.clone(),
            },
        ],
    }
}

fn additional_requirements() -> Vec<PlaybackClosureRequirement> {
    vec![
        PlaybackClosureRequirement {
            object_ref: digest("content-manifest"),
            role: PlaybackPodMemberRole::ContentManifest,
        },
        PlaybackClosureRequirement {
            object_ref: digest("sealed-bundle"),
            role: PlaybackPodMemberRole::SealedReproductionBundle,
        },
    ]
}

fn capsule_members(requirements: Vec<PlaybackClosureRequirement>) -> Vec<PlaybackPodMember> {
    let mut roles = std::collections::BTreeMap::<String, Vec<PlaybackPodMemberRole>>::new();
    for requirement in requirements {
        roles.entry(requirement.object_ref).or_default().push(requirement.role);
    }
    let members: Vec<_> = roles
        .into_iter()
        .map(|(object_ref, mut roles)| {
            roles.sort();
            roles.dedup();
            PlaybackPodMember {
                codec: member_codec(&roles),
                object_ref,
                roles,
                length_bytes: MEMBER_BYTES,
                protection: PlaybackMemberProtection::Public,
            }
        })
        .collect();
    assert!(!members.is_empty());
    assert!(members.iter().all(|member| !member.roles.is_empty()));
    members
}

fn member_codec(roles: &[PlaybackPodMemberRole]) -> PlaybackMemberCodec {
    if roles.contains(&PlaybackPodMemberRole::ContentManifest) {
        PlaybackMemberCodec::ContentManifestV1
    } else if roles.contains(&PlaybackPodMemberRole::SealedReproductionBundle) {
        PlaybackMemberCodec::SealedReproductionBundleV1
    } else {
        PlaybackMemberCodec::CanonicalPreservesV1
    }
}

fn transition_input(label: &str) -> PlaybackTransitionInput {
    PlaybackTransitionInput {
        kind: PlaybackTransitionInputKind::Command,
        input_ref: digest(label),
        schema_ref: digest(&format!("{label}-schema")),
        length_bytes: MEMBER_BYTES,
    }
}
