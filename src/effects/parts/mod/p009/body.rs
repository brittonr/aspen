
fn handler_profile_admission_receipt_value(input: &HandlerProfileAdmissionValueInput<'_>) -> Result<IoValue> {
    validate_decision(input.decision)?;
    require_ref(input.manifest_ref, "handler profile admission manifest ref")?;
    require_ref(input.handler_profile_ref, "handler profile admission profile ref")?;
    validate_handler_profile(input.handler_profile)?;
    validate_declared_effects(input.supported_effects)?;
    validate_effect_determinism_class(input.determinism_class)?;
    validate_effect_replay_class(input.replay_class)?;
    require_ref(input.policy_ref, "handler profile admission policy ref")?;
    require_ref(input.capability_context_ref, "handler profile admission capability context ref")?;
    validate_refs(input.resource_refs, "handler profile admission resource ref")?;
    validate_refs(input.evidence_refs, "handler profile admission evidence ref")?;
    Ok(record("handler-profile-admission-receipt-v1", vec![
        string(HANDLER_PROFILE_ADMISSION_RECEIPT_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("manifest", vec![string(input.manifest_ref)]),
        record("handler-profile", vec![string(input.handler_profile_ref), string(input.handler_profile)]),
        record("supported-effects", vec![sequence(
            input.supported_effects.iter().map(declared_effect_value).collect(),
        )]),
        record("determinism", vec![string(input.determinism_class)]),
        record("replay", vec![string(input.replay_class)]),
        record("policy", vec![string(input.policy_ref), string(input.capability_context_ref)]),
        refs_record("resources", input.resource_refs),
        diagnostics_record(input.diagnostics),
        refs_record("evidence", input.evidence_refs),
        handler_profile_admission_checks_value(),
    ]))
}

fn effect_profile_replay_binding_value(input: &EffectProfileReplayBindingValueInput<'_>) -> Result<IoValue> {
    validate_decision(input.decision)?;
    validate_effect_profile_integration_kind(input.integration_kind)?;
    require_ref(input.subject_ref, "effect profile replay subject ref")?;
    require_ref(input.effect_manifest_ref, "effect profile replay manifest ref")?;
    require_ref(input.handler_profile_ref, "effect profile replay handler profile ref")?;
    require_ref(input.profile_admission_ref, "effect profile replay admission ref")?;
    if let Some(compatibility_ref) = input.compatibility_ref {
        require_ref(compatibility_ref, "effect profile replay compatibility ref")?;
    }
    validate_refs(input.evidence_refs, "effect profile replay evidence ref")?;
    Ok(record("effect-profile-replay-binding-v1", vec![
        string(EFFECT_PROFILE_REPLAY_BINDING_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("integration", vec![string(input.integration_kind)]),
        record("subject", vec![string(input.subject_ref)]),
        record("effect-manifest", vec![string(input.effect_manifest_ref)]),
        record("handler-profile", vec![string(input.handler_profile_ref)]),
        record("profile-admission", vec![string(input.profile_admission_ref)]),
        record("compatibility", vec![optional_ref_value(input.compatibility_ref)]),
        diagnostics_record(input.diagnostics),
        refs_record("evidence", input.evidence_refs),
        effect_profile_replay_binding_checks_value(),
    ]))
}

fn parse_supported_effect_count(value: &Value<IoValue>) -> Result<usize> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, "supported-effects", 1)?;
    let sequence = required_sequence(&record[0], "supported effects")?;
    for effect in sequence.iter() {
        let effect = value_to_iovalue(effect);
        declared_effect_fields(&effect)?;
    }
    Ok(sequence.len())
}

fn handler_profile_admission_checks_value() -> IoValue {
    checks_value(&[
        "handler-profile-admission-receipt",
        "effect-manifest-bound",
        "handler-profile-bound",
        "operation-schema-bound",
        "resource-bounds-bound",
        "capability-context-bound",
        "unison-prior-art-only",
    ])
}

fn effect_profile_replay_binding_checks_value() -> IoValue {
    checks_value(&[
        "effect-manifest-ref-bound",
        "handler-profile-ref-bound",
        "profile-admission-ref-bound",
        "profile-change-denies-without-compatibility",
    ])
}
