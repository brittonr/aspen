use molten_preserves_shell::record;
use molten_preserves_shell::sequence;
use molten_preserves_shell::string;
use molten_preserves_shell::u64_value;
use preserves::IOValue;

// Identity projections. Each destructures its DTO exhaustively (no `..`) and matches enums without
// a wildcard, so an upstream field or variant change fails to compile here instead of silently
// entering or escaping an identity. Every collection is projected as an ordered Preserves sequence
// in its declared order.

pub(super) fn strings_value(values: &[String]) -> IOValue {
    sequence(values.iter().map(string).collect())
}

pub(super) fn msr_indices_value(indices: &[u32]) -> IOValue {
    sequence(indices.iter().map(|index| u64_value(u64::from(*index))).collect())
}

pub(super) fn tagged_digest_value(digest: &chaoscontrol_snapshot_descriptor::TaggedDigest) -> IOValue {
    let chaoscontrol_snapshot_descriptor::TaggedDigest { algorithm, hex } = digest;
    let algorithm = match algorithm {
        chaoscontrol_snapshot_descriptor::DigestAlgorithm::Blake3 => "blake3",
        chaoscontrol_snapshot_descriptor::DigestAlgorithm::Sha256 => "sha256",
    };
    record("tagged-digest", vec![string(algorithm), string(hex)])
}

fn content_identity_value(content: &chaoscontrol_snapshot_descriptor::ContentIdentity) -> IOValue {
    let chaoscontrol_snapshot_descriptor::ContentIdentity {
        digest,
        length_bytes,
        codec,
    } = content;
    record("content-identity", vec![tagged_digest_value(digest), u64_value(*length_bytes), string(codec)])
}

pub(super) fn payload_closure_value(payload: &chaoscontrol_snapshot_descriptor::PayloadClosure) -> IOValue {
    let chaoscontrol_snapshot_descriptor::PayloadClosure {
        kind,
        logical_payload,
        manifest,
        members,
    } = payload;
    let kind = match kind {
        chaoscontrol_snapshot_descriptor::ClosureKind::Monolithic => "monolithic",
        chaoscontrol_snapshot_descriptor::ClosureKind::Chunked => "chunked",
    };
    let manifest = match manifest {
        Some(manifest) => record("some", vec![content_identity_value(manifest)]),
        None => record("none", Vec::new()),
    };
    let members = members
        .iter()
        .map(|member| {
            let chaoscontrol_snapshot_descriptor::ClosureMember { order, role, content } = member;
            let role = match role {
                chaoscontrol_snapshot_descriptor::ClosureRole::SnapshotPayload => "snapshot-payload",
                chaoscontrol_snapshot_descriptor::ClosureRole::SnapshotChunk => "snapshot-chunk",
            };
            record("closure-member", vec![
                u64_value(u64::from(*order)),
                string(role),
                content_identity_value(content),
            ])
        })
        .collect();
    record("payload-closure", vec![
        string(kind),
        content_identity_value(logical_payload),
        manifest,
        sequence(members),
    ])
}

pub(super) fn devices_value(devices: &[chaoscontrol_snapshot_descriptor::DeviceCohort]) -> IOValue {
    sequence(
        devices
            .iter()
            .map(|device| {
                let chaoscontrol_snapshot_descriptor::DeviceCohort {
                    identity,
                    queue_count,
                    backend,
                } = device;
                let chaoscontrol_snapshot_descriptor::DeviceIdentity {
                    base_address,
                    irq,
                    device_id,
                } = identity;
                let backend = match backend {
                    chaoscontrol_snapshot_descriptor::DeviceBackend::Network => "network",
                    chaoscontrol_snapshot_descriptor::DeviceBackend::Block => "block",
                    chaoscontrol_snapshot_descriptor::DeviceBackend::Entropy => "entropy",
                };
                record("device-cohort", vec![
                    u64_value(*base_address),
                    u64_value(u64::from(*irq)),
                    u64_value(u64::from(*device_id)),
                    u64_value(u64::from(*queue_count)),
                    string(backend),
                ])
            })
            .collect(),
    )
}

pub(super) fn state_owner_value(owner: &chaoscontrol_snapshot_descriptor::StateOwner) -> IOValue {
    let chaoscontrol_snapshot_descriptor::StateOwner { owner_id, schema_id } = owner;
    record("state-owner", vec![string(owner_id), string(schema_id)])
}

pub(crate) fn guest_artifact_value(artifact: &chaoscontrol_snapshot_descriptor::GuestArtifact) -> IOValue {
    let chaoscontrol_snapshot_descriptor::GuestArtifact { role, content } = artifact;
    let role = match role {
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::Kernel => "kernel",
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::Initrd => "initrd",
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::DiskImage => "disk-image",
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::GuestBinary => "guest-binary",
    };
    record("guest-artifact", vec![string(role), content_identity_value(content)])
}

pub(crate) fn guest_artifacts_value(artifacts: &[chaoscontrol_snapshot_descriptor::GuestArtifact]) -> IOValue {
    sequence(artifacts.iter().map(guest_artifact_value).collect())
}
