use std::path::Path;

use molten::world_promotion::WorldEffectIntentMaterial;
use molten::world_promotion::canonical_intent_material;
use molten_core::world_promotion::WorldIntentReleaseClass;
use molten_core::world_promotion::WorldPromotionAdapterRef;
use molten_core::world_promotion::WorldPromotionHandlerRef;
use molten_core::world_promotion::WorldSemanticIntentRef;
use serde_json::json;

use super::TestResult;
use super::fail;
use super::path_str;
use super::reference;
use super::run_success;
use super::write;

/// The content reference of the release intent's material when its adapter is `adapter`.
pub fn reference_for_adapter(adapter: &str) -> TestResult<String> {
    let material = canonical_intent_material(&WorldEffectIntentMaterial {
        semantic_ref: WorldSemanticIntentRef::new(reference("semantic")).map_err(|err| fail("semantic", err))?,
        handler_ref: WorldPromotionHandlerRef::new(reference("handler")).map_err(|err| fail("handler", err))?,
        adapter_ref: WorldPromotionAdapterRef::new(reference(adapter)).map_err(|err| fail("adapter", err))?,
        release_class: WorldIntentReleaseClass::Release,
    })
    .map_err(|err| fail("intent material", err))?;
    Ok(material.record_ref)
}

/// Publishes the release intent's material with `adapter` through the public
/// command and returns the printed intent reference.
pub fn publish_intent(root: &Path, adapter: &str) -> TestResult<String> {
    let intent_path = root.join(format!("intent-{adapter}.json"));
    write(
        &intent_path,
        json!({
            "semantic_ref": reference("semantic"),
            "handler_ref": reference("handler"),
            "adapter_ref": reference(adapter),
            "release_class": "release",
        }),
    )?;
    let stdout = run_success(&[
        "publish-intent",
        "--state-root",
        path_str(root)?,
        "--intent",
        path_str(&intent_path)?,
    ])?;
    assert!(stdout.contains("authority_granted=false\n"), "stdout={stdout}");
    let intent_ref = stdout
        .lines()
        .find_map(|line| line.strip_prefix("intent_ref="))
        .ok_or_else(|| format!("missing intent_ref line in stdout={stdout}"))?
        .to_string();
    assert_eq!(intent_ref, reference_for_adapter(adapter)?);
    Ok(intent_ref)
}
