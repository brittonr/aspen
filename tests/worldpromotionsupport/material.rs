/// The content reference of the release intent's material when its adapter is `adapter`.
pub fn reference_for_adapter(adapter: &str) -> super::TestResult<String> {
    let material =
        molten::world_promotion::canonical_intent_material(&molten::world_promotion::WorldEffectIntentMaterial {
            semantic_ref: molten_core::world_promotion::WorldSemanticIntentRef::new(super::reference("semantic"))
                .map_err(|err| super::fail("semantic", err))?,
            handler_ref: molten_core::world_promotion::WorldPromotionHandlerRef::new(super::reference("handler"))
                .map_err(|err| super::fail("handler", err))?,
            adapter_ref: molten_core::world_promotion::WorldPromotionAdapterRef::new(super::reference(adapter))
                .map_err(|err| super::fail("adapter", err))?,
            release_class: molten_core::world_promotion::RolloutIntentReleaseClass::Release,
        })
        .map_err(|err| super::fail("intent material", err))?;
    Ok(material.record_ref)
}

/// Publishes the release intent's material with `adapter` through the public
/// command and returns the printed intent reference.
pub fn publish_intent(root: &std::path::Path, adapter: &str) -> super::TestResult<String> {
    let intent_path = root.join(format!("intent-{adapter}.json"));
    super::write(
        &intent_path,
        serde_json::json!({
            "semantic_ref": super::reference("semantic"),
            "handler_ref": super::reference("handler"),
            "adapter_ref": super::reference(adapter),
            "release_class": "release",
        }),
    )?;
    let stdout = super::run_success(&[
        "publish-intent",
        "--state-root",
        super::path_str(root)?,
        "--intent",
        super::path_str(&intent_path)?,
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
