use super::*;

pub struct EmbeddedExecutionAudit {
    pub descriptor_ref: String,
    pub activation_ref: String,
    pub runtime: molten_engine_shell::RuntimeState,
    pub history: Vec<molten_preserves_core::model::PackedValue>,
    pub unresolved_effects: Vec<molten_engine_shell::RuntimeEvent>,
    pub canonical_image: Vec<u8>,
}

/// Effect-free process-restart recovery of an already activated selected profile.
pub fn read_local_logical_runtime(
    root: &molten_node_host::node_state::DirectoryRoot,
) -> molten_node_host::error::Result<EmbeddedExecutionAudit> {
    let store = RuntimeStore::open_mode(root, false)?;
    let descriptor_bytes = store
        .read("descriptor")?
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("no active runtime descriptor"))?;
    let (descriptor, canonical) = parse_canonical_checkpoint_descriptor(&descriptor_bytes)?;
    if descriptor.profile_ref.as_str() != local_logical_profile_ref()?
        || descriptor.cohort != observe_local_logical_cohort()?
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "activated runtime profile/cohort differs from observed process",
        ));
    }
    if store.read("active-descriptor")?.as_deref() != Some(canonical.artifact_ref.as_bytes()) {
        return Err(molten_node_host::error::Failure::invalid_harness("active runtime descriptor crossed"));
    }
    let canonical_image = store
        .read("image")?
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("active runtime image missing"))?;
    let image = super::super::localprofile::LogicalRuntimeImage::from_bytes(&canonical_image)?;
    let projections = image.projections(&descriptor.cohort)?;
    for component in &descriptor.components {
        let bytes = projections
            .get(&component.kind)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("active inventory missing"))?;
        if molten_preserves_shell::content_ref_from_bytes(bytes) != component.identity {
            return Err(molten_node_host::error::Failure::invalid_harness("active runtime component identity changed"));
        }
    }
    let activation = store
        .read("activation")?
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("active runtime activation missing"))?;
    let decoded = molten_preserves_shell::strict_canonical_decode(&activation)?;
    let fields = molten_preserves_shell::simple_record_fields(&decoded.value, "runtime-spine-activation-v1", 6)?;
    let generation = fields[4]
        .as_u64()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("activation generation missing"))?
        .map_err(store_error)?;
    let is_identity_match = molten_preserves_shell::required_string_field(&fields[0], "activation descriptor")?
        == canonical.artifact_ref
        && molten_preserves_shell::required_string_field(&fields[1], "activation destination")?
            == super::super::local::destination_identity(root)?;
    let is_runtime_match = molten_preserves_shell::required_string_field(&fields[2], "activation runtime state")?
        == image.snapshot.snapshot_ref()
        && molten_preserves_shell::required_string_field(&fields[5], "activation effects")?
            == "unresolved-effects-not-dispatched";
    if !is_identity_match || !is_runtime_match || generation == 0 {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "activation readback binding differs from reconstructed runtime",
        ));
    }
    molten_preserves_shell::required_content_ref_string(&fields[3], "activation admission")?;
    debug_assert!(is_identity_match && is_runtime_match);
    debug_assert!(generation > 0);
    Ok(EmbeddedExecutionAudit {
        descriptor_ref: canonical.artifact_ref,
        activation_ref: molten_preserves_shell::content_ref_from_bytes(&activation),
        runtime: molten_engine_shell::RuntimeState::from_snapshot(image.snapshot)?,
        history: image.history,
        unresolved_effects: image.unresolved_effects,
        canonical_image,
    })
}
