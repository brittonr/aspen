// pqc-interop-quarantine: world-snapshot v1 Ed25519 operator-overlay signing interop pending
// ML-DSA-87 snapshot v2 migration

const OVERLAY_DOMAIN: &str = "onixresearch.molten.world-snapshot.operator-overlay.v1";

pub(super) struct CaptureInput<'a> {
    pub(super) image: &'a std::path::Path,
    pub(super) state_root: &'a std::path::Path,
    pub(super) signer: &'a str,
    pub(super) commit_ref: &'a str,
    pub(super) out: &'a std::path::Path,
}

pub(super) fn parse_signer(trusted_signer: &str) -> molten::failures::Result<ed25519_dalek::VerifyingKey> {
    let bytes = hex::decode(trusted_signer)
        .map_err(|_| molten::failures::Failure::invalid_harness("trusted signer must be 64 hex characters"))?;
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| molten::failures::Failure::invalid_harness("trusted signer must be 64 hex characters"))?;
    ed25519_dalek::VerifyingKey::from_bytes(&bytes)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("trusted signer: {error}")))
}

pub(super) fn capture(input: CaptureInput<'_>) -> molten::failures::Result<()> {
    let bytes = read_bounded(input.image, molten::world_snapshot::MAX_LOCAL_LOGICAL_IMAGE_BYTES)?;
    let image = molten::world_snapshot::LogicalRuntimeImage::from_bytes(&bytes)?;
    let commit = molten_core::world_commit::WorldCommitRef::new(input.commit_ref.to_string())
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("snapshot commit: {error:?}")))?;
    let adapter =
        molten::world_snapshot::EmbeddedLogicalCheckpoint::open(input.state_root, parse_signer(input.signer)?)?;
    let descriptor = adapter.prepare_bundle(&image, commit)?;
    let canonical = molten::world_snapshot::canonical_checkpoint_descriptor(&descriptor)?;
    std::fs::write(input.out, &canonical.bytes).map_err(molten::failures::Failure::from)?;
    println!("profile={}", molten::world_snapshot::LOCAL_LOGICAL_RUNTIME_PROFILE);
    println!("descriptor_ref={}", canonical.artifact_ref);
    println!("destination_ref={}", adapter.destination_ref());
    Ok(())
}

pub(super) fn readback(state_root: &std::path::Path, out: &std::path::Path) -> molten::failures::Result<()> {
    let root = molten::node_state::DirectoryRoot::open_existing(state_root)?;
    let readback = molten::world_snapshot::read_local_logical_runtime(&root)?;
    std::fs::write(out, &readback.canonical_image).map_err(molten::failures::Failure::from)?;
    println!("descriptor_ref={}", readback.descriptor_ref);
    println!("activation_ref={}", readback.activation_ref);
    println!("runtime_state_ref={}", readback.runtime.snapshot().snapshot_ref());
    println!("unresolved_effects={} dispatched_effects=0", readback.unresolved_effects.len());
    Ok(())
}

pub(super) fn load_descriptor(
    path: &std::path::Path,
) -> molten::failures::Result<(
    molten_core::world_snapshot::CheckpointDescriptor,
    molten::world_snapshot::CanonicalCheckpointArtifact,
)> {
    let bytes = read_bounded(path, molten_core::world_snapshot::MAX_SNAPSHOT_CANONICAL_BYTES as u64)?;
    molten::world_snapshot::parse_canonical_checkpoint_descriptor(&bytes)
}

fn read_bounded(path: &std::path::Path, maximum: u64) -> molten::failures::Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(molten::failures::Failure::from)?;
    if file.metadata().map_err(molten::failures::Failure::from)?.len() > maximum {
        return Err(molten::failures::Failure::invalid_harness("snapshot operator input exceeds byte bound"));
    }
    let mut bytes = Vec::new();
    file.take(maximum.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    if bytes.len() as u64 > maximum {
        return Err(molten::failures::Failure::invalid_harness("snapshot operator input grew beyond byte bound"));
    }
    Ok(bytes)
}

pub(super) fn clone_child(
    descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    index: u32,
) -> molten::failures::Result<molten_core::world_snapshot::CloneChild> {
    Ok(molten_core::world_snapshot::CloneChild {
        parent_ref: descriptor.commit_ref.clone(),
        memory_overlay: overlay(descriptor, index, "memory")?,
        device_overlay: overlay(descriptor, index, "device")?,
        disk_overlay: overlay(descriptor, index, "disk")?,
        endpoint_overlay: overlay(descriptor, index, "endpoint")?,
    })
}

fn overlay(
    descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    index: u32,
    surface: &str,
) -> molten::failures::Result<molten_core::world_snapshot::OverlayIdentity> {
    let mut hasher = blake3::Hasher::new_derive_key(OVERLAY_DOMAIN);
    molten::codec::hash_length_prefixed_le_str(
        &mut hasher,
        descriptor.commit_ref.as_str(),
        molten::codec::FieldLabel("world snapshot CLI value"),
    )?;
    hasher.update(&index.to_le_bytes());
    molten::codec::hash_length_prefixed_le_str(
        &mut hasher,
        surface,
        molten::codec::FieldLabel("world snapshot CLI value"),
    )?;
    Ok(molten_core::world_snapshot::OverlayIdentity(format!("blake3:{}", hasher.finalize().to_hex())))
}

pub(super) fn write_optional(path: Option<&std::path::Path>, bytes: &[u8]) -> molten::failures::Result<()> {
    if let Some(path) = path {
        std::fs::write(path, bytes).map_err(molten::failures::Failure::from)?;
    }
    Ok(())
}
