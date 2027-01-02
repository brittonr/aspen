use molten_core::world_replay::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SealedReproBundleKind {
    Report,
    Failure,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedSealedReproBundle {
    pub kind: SealedReproBundleKind,
    pub bundle_ref: String,
    pub loss_classification: Option<String>,
    pub private_bundle_profile_ref: Option<String>,
}

pub trait SealedReproBundleParser {
    fn parse_repro_bundle(
        &self,
        bundle_value: &preserves::IOValue,
    ) -> molten_node_host::error::Result<ParsedSealedReproBundle>;
}

// r[impl molten.world_replay.capsule]
// r[impl molten.world_commit.replay_sealed_observation_and_full_comparison]
/// Pair a transition trace with its canonical record bytes as the capsule's
/// trace member.
///
/// The record must be exactly the canonical encoding of `trace`: the trace is
/// validated (including its `trace_ref` identity) and re-encoded, and the
/// record's bytes and record ref must match that encoding, so the member's
/// object ref can never name one trace while carrying another trace's bytes.
pub fn playback_trace_member(
    trace: &PlaybackTransitionTrail,
    record: &super::CanonicalPlaybackEntry,
) -> molten_node_host::error::Result<(PlaybackPodMember, super::PlaybackMemberPayload)> {
    if record.kind != super::WORLD_TRANSITION_TRACE_RECORD {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay trace adapter received the wrong record kind",
        ));
    }
    let expected = super::canonical_transition_trace(trace)?;
    if record.bytes != expected.bytes || record.record_ref != expected.record_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay trace record bytes do not encode the trace they are paired with",
        ));
    }
    debug_assert_eq!(record.kind, super::WORLD_TRANSITION_TRACE_RECORD);
    debug_assert_eq!(record.record_ref, expected.record_ref);
    member_payload(
        trace.trace_ref.clone(),
        vec![PlaybackPodMemberRole::Trace],
        PlaybackMemberCodec::CanonicalPreservesV1,
        PlaybackMemberProtection::Public,
        record.bytes.clone(),
    )
}

pub fn playback_commit_member(
    commit: &molten_world_commit_merge::world_commit::CanonicalRevision,
) -> molten_node_host::error::Result<(PlaybackPodMember, super::PlaybackMemberPayload)> {
    member_payload(
        commit.commit_ref.as_str().to_string(),
        vec![PlaybackPodMemberRole::WorldCommit],
        PlaybackMemberCodec::CanonicalPreservesV1,
        PlaybackMemberProtection::Public,
        commit.bytes.clone(),
    )
}

pub fn playback_snapshot_descriptor_member(
    descriptor: &molten_world_snapshot::CanonicalCheckpointArtifact,
) -> molten_node_host::error::Result<(PlaybackPodMember, super::PlaybackMemberPayload)> {
    member_payload(
        descriptor.artifact_ref.clone(),
        vec![PlaybackPodMemberRole::SnapshotDescriptor],
        PlaybackMemberCodec::CanonicalPreservesV1,
        PlaybackMemberProtection::Public,
        descriptor.bytes.clone(),
    )
}

// r[impl molten.world_replay.capsule]
pub fn playback_content_manifest_member(
    descriptor: &molten_core::content_store_adapter::ContentManifestDescriptor,
    canonical_manifest_bytes: &[u8],
) -> molten_node_host::error::Result<(PlaybackPodMember, super::PlaybackMemberPayload)> {
    let issues = molten_core::content_store_adapter::validate_manifest_descriptor(descriptor);
    if !issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world replay content manifest denied: {issues:?}"
        )));
    }
    let observed_ref = molten_preserves_shell::content_ref_from_bytes(canonical_manifest_bytes);
    if observed_ref != descriptor.manifest_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay content manifest bytes do not match the manifest identity",
        ));
    }
    debug_assert!(issues.is_empty());
    debug_assert_eq!(observed_ref, descriptor.manifest_ref);
    member_payload(
        descriptor.manifest_ref.clone(),
        vec![PlaybackPodMemberRole::ContentManifest],
        PlaybackMemberCodec::ContentManifestV1,
        PlaybackMemberProtection::Public,
        canonical_manifest_bytes.to_vec(),
    )
}

// r[impl molten.world_replay.capsule]
pub fn playback_sealed_reproduction_member_with(
    bundle_value: &preserves::IOValue,
    parser: &dyn SealedReproBundleParser,
) -> molten_node_host::error::Result<(PlaybackPodMember, super::PlaybackMemberPayload)> {
    let bundle = parser.parse_repro_bundle(bundle_value)?;
    if bundle.kind != SealedReproBundleKind::Report {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "failure reproduction bundles cannot satisfy a world replay capsule",
        ));
    }
    if bundle.loss_classification.as_deref() == Some("diagnostic-only") {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "diagnostic-only reproduction bundles cannot satisfy a world replay capsule",
        ));
    }
    let protection = if bundle.loss_classification.as_deref() == Some("requires-reveal") {
        let descriptor_ref = bundle.private_bundle_profile_ref.ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness(
                "encrypted reproduction bundle lacks its protection descriptor",
            )
        })?;
        PlaybackMemberProtection::Ciphertext { descriptor_ref }
    } else {
        PlaybackMemberProtection::Public
    };
    let bytes = molten_preserves_shell::canonical_bytes(bundle_value)?;
    let object_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);
    if object_ref != bundle.bundle_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "sealed reproduction bundle identity does not match canonical bytes",
        ));
    }
    debug_assert_eq!(bundle.kind, SealedReproBundleKind::Report);
    debug_assert_eq!(object_ref, bundle.bundle_ref);
    member_payload(
        object_ref,
        vec![PlaybackPodMemberRole::SealedReproductionBundle],
        PlaybackMemberCodec::SealedReproductionBundleV1,
        protection,
        bytes,
    )
}

pub fn playback_raw_member(
    roles: Vec<PlaybackPodMemberRole>,
    protection: PlaybackMemberProtection,
    bytes: Vec<u8>,
) -> molten_node_host::error::Result<(PlaybackPodMember, super::PlaybackMemberPayload)> {
    let object_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);
    member_payload(object_ref, roles, PlaybackMemberCodec::RawBytesV1, protection, bytes)
}

fn member_payload(
    object_ref: String,
    mut roles: Vec<PlaybackPodMemberRole>,
    codec: PlaybackMemberCodec,
    protection: PlaybackMemberProtection,
    bytes: Vec<u8>,
) -> molten_node_host::error::Result<(PlaybackPodMember, super::PlaybackMemberPayload)> {
    molten_preserves_shell::validate_content_ref(&object_ref).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("world replay adapter produced a noncanonical object ref")
    })?;
    if bytes.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay capsule member bytes must not be empty",
        ));
    }
    let length_bytes = u64::try_from(bytes.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("world replay capsule member length exceeds u64")
    })?;
    if length_bytes > MAX_WORLD_REPLAY_MEMBER_BYTES {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay capsule member exceeds the byte bound",
        ));
    }
    roles.sort();
    roles.dedup();
    if roles.is_empty() || roles.len() > MAX_WORLD_REPLAY_ROLES_PER_MEMBER {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay capsule member roles are empty or overbound",
        ));
    }
    debug_assert!(length_bytes > 0 && length_bytes <= MAX_WORLD_REPLAY_MEMBER_BYTES);
    debug_assert!(!roles.is_empty() && roles.len() <= MAX_WORLD_REPLAY_ROLES_PER_MEMBER);
    Ok((
        PlaybackPodMember {
            object_ref: object_ref.clone(),
            roles,
            codec,
            length_bytes,
            protection,
        },
        super::PlaybackMemberPayload { object_ref, bytes },
    ))
}
