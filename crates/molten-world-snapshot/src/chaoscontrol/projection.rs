// Identity projections. Each destructures its DTO exhaustively (no `..`) and matches enums without
// a wildcard, so an upstream field or variant change fails to compile here instead of silently
// entering or escaping an identity. Every collection is projected as an ordered Preserves sequence
// in its declared order.

pub(super) fn strings_value(values: &[String]) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.iter().map(molten_preserves_shell::string).collect())
}

pub(super) fn msr_indices_value(indices: &[u32]) -> preserves::IOValue {
    molten_preserves_shell::sequence(
        indices.iter().map(|index| molten_preserves_shell::u64_value(u64::from(*index))).collect(),
    )
}

pub(super) fn tagged_digest_value(digest: &chaoscontrol_snapshot_descriptor::TaggedDigest) -> preserves::IOValue {
    let chaoscontrol_snapshot_descriptor::TaggedDigest { algorithm, hex } = digest;
    let algorithm = match algorithm {
        chaoscontrol_snapshot_descriptor::DigestAlgorithm::Blake3 => "blake3",
        chaoscontrol_snapshot_descriptor::DigestAlgorithm::Sha256 => "sha256",
    };
    molten_preserves_shell::record("tagged-digest", vec![
        molten_preserves_shell::string(algorithm),
        molten_preserves_shell::string(hex),
    ])
}

fn content_identity_value(content: &chaoscontrol_snapshot_descriptor::ContentIdentity) -> preserves::IOValue {
    let chaoscontrol_snapshot_descriptor::ContentIdentity {
        digest,
        length_bytes,
        codec,
    } = content;
    molten_preserves_shell::record("content-identity", vec![
        tagged_digest_value(digest),
        molten_preserves_shell::u64_value(*length_bytes),
        molten_preserves_shell::string(codec),
    ])
}

pub(super) fn payload_closure_value(payload: &chaoscontrol_snapshot_descriptor::PayloadClosure) -> preserves::IOValue {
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
        Some(manifest) => molten_preserves_shell::record("some", vec![content_identity_value(manifest)]),
        None => molten_preserves_shell::record("none", Vec::new()),
    };
    let members: Vec<_> = members
        .iter()
        .map(|member| {
            let chaoscontrol_snapshot_descriptor::ClosureMember { order, role, content } = member;
            let role = match role {
                chaoscontrol_snapshot_descriptor::ClosureRole::SnapshotPayload => "snapshot-payload",
                chaoscontrol_snapshot_descriptor::ClosureRole::SnapshotChunk => "snapshot-chunk",
            };
            molten_preserves_shell::record("closure-member", vec![
                molten_preserves_shell::u64_value(u64::from(*order)),
                molten_preserves_shell::string(role),
                content_identity_value(content),
            ])
        })
        .collect();
    debug_assert_eq!(members.len(), payload.members.len());
    debug_assert!(!kind.is_empty());
    molten_preserves_shell::record("payload-closure", vec![
        molten_preserves_shell::string(kind),
        content_identity_value(logical_payload),
        manifest,
        molten_preserves_shell::sequence(members),
    ])
}

pub(super) fn devices_value(devices: &[chaoscontrol_snapshot_descriptor::DeviceCohort]) -> preserves::IOValue {
    molten_preserves_shell::sequence(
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
                molten_preserves_shell::record("device-cohort", vec![
                    molten_preserves_shell::u64_value(*base_address),
                    molten_preserves_shell::u64_value(u64::from(*irq)),
                    molten_preserves_shell::u64_value(u64::from(*device_id)),
                    molten_preserves_shell::u64_value(u64::from(*queue_count)),
                    molten_preserves_shell::string(backend),
                ])
            })
            .collect(),
    )
}

pub(super) fn state_owner_value(owner: &chaoscontrol_snapshot_descriptor::StateOwner) -> preserves::IOValue {
    let chaoscontrol_snapshot_descriptor::StateOwner { owner_id, schema_id } = owner;
    molten_preserves_shell::record("state-owner", vec![
        molten_preserves_shell::string(owner_id),
        molten_preserves_shell::string(schema_id),
    ])
}

pub(crate) fn guest_artifact_value(artifact: &chaoscontrol_snapshot_descriptor::GuestArtifact) -> preserves::IOValue {
    let chaoscontrol_snapshot_descriptor::GuestArtifact { role, content } = artifact;
    let role = match role {
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::Kernel => "kernel",
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::Initrd => "initrd",
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::DiskImage => "disk-image",
        chaoscontrol_snapshot_descriptor::GuestArtifactRole::GuestBinary => "guest-binary",
    };
    molten_preserves_shell::record("guest-artifact", vec![
        molten_preserves_shell::string(role),
        content_identity_value(content),
    ])
}

pub(crate) fn guest_artifacts_value(
    artifacts: &[chaoscontrol_snapshot_descriptor::GuestArtifact],
) -> preserves::IOValue {
    molten_preserves_shell::sequence(artifacts.iter().map(guest_artifact_value).collect())
}
