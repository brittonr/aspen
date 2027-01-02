use serde::Deserialize;

/// One intent named by a promotion request document.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IntentDocument {
    intent_ref: String,
    semantic_ref: String,
    handler_ref: String,
    adapter_ref: String,
    release_class: Option<String>,
}

/// Intent material to publish. Its intent reference is derived from the
/// canonical bytes, so the document cannot name one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IntentPayload {
    semantic_ref: String,
    handler_ref: String,
    adapter_ref: String,
    release_class: String,
}

pub(super) fn parse_intent(
    document: IntentDocument,
) -> molten::failures::Result<molten_core::world_promotion::RolloutEffectIntent> {
    Ok(molten_core::world_promotion::RolloutEffectIntent {
        intent_ref: molten_core::world_promotion::WorldEffectIntentRef::new(document.intent_ref)
            .map_err(super::reference_error)?,
        semantic_ref: molten_core::world_promotion::WorldSemanticIntentRef::new(document.semantic_ref)
            .map_err(super::reference_error)?,
        handler_ref: molten_core::world_promotion::WorldPromotionHandlerRef::new(document.handler_ref)
            .map_err(super::reference_error)?,
        adapter_ref: molten_core::world_promotion::WorldPromotionAdapterRef::new(document.adapter_ref)
            .map_err(super::reference_error)?,
        release_class: document.release_class.as_deref().map(parse_release_class).transpose()?,
    })
}

/// Publishes canonical intent material into the state root's content-addressed
/// material store. Availability grants no authority: promotion still requires
/// the signed closure to name the reference and the plan to match the material.
pub(super) fn publish_intent(
    state_root: &std::path::Path,
    intent_path: &std::path::Path,
) -> molten::failures::Result<()> {
    let document: IntentPayload = serde_json::from_slice(&std::fs::read(intent_path)?)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("parse intent material: {error}")))?;
    let intent = molten::world_promotion::EffectIntentPayload {
        semantic_ref: molten_core::world_promotion::WorldSemanticIntentRef::new(document.semantic_ref)
            .map_err(super::reference_error)?,
        handler_ref: molten_core::world_promotion::WorldPromotionHandlerRef::new(document.handler_ref)
            .map_err(super::reference_error)?,
        adapter_ref: molten_core::world_promotion::WorldPromotionAdapterRef::new(document.adapter_ref)
            .map_err(super::reference_error)?,
        release_class: parse_release_class(&document.release_class)?,
    };
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let mut material = molten::world_promotion::LocalIntentArchive::from_storage(
        root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?,
    );
    let intent_ref = material.publish(&intent)?;
    debug_assert!(!intent_ref.as_str().is_empty(), "published intent_ref must be non-empty");
    debug_assert!(!state_root.as_os_str().is_empty(), "state_root path must be non-empty");
    println!("intent_ref={intent_ref}");
    println!("authority_granted=false");
    Ok(())
}

fn parse_release_class(
    value: &str,
) -> molten::failures::Result<molten_core::world_promotion::RolloutIntentReleaseClass> {
    molten_core::world_promotion::RolloutIntentReleaseClass::parse(value)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("unsupported intent release class"))
}
