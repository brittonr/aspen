use super::super::*;

pub(in super::super) fn validate_key_input(input: &KeyInput) -> Result<()> {
    validate_operation(&input.operation)?;
    validate_non_empty(&input.version, crate::codec::FieldLabel("eval cache key version"))?;
    validate_ref(&input.input_ref, crate::codec::FieldLabel("eval cache input ref"))?;
    validate_refs(&input.artifact_refs, "eval cache artifact ref")?;
    validate_refs(&input.input_refs, "eval cache input context ref")?;
    validate_ref(&input.dependency_closure_hash, crate::codec::FieldLabel("eval cache dependency closure hash"))?;
    validate_refs(&input.dependency_refs, "eval cache dependency ref")?;
    validate_refs(&input.schema_refs, "eval cache schema ref")?;
    if let Some(handler_profile_ref) = input.handler_profile_ref.as_ref() {
        validate_ref(handler_profile_ref, crate::codec::FieldLabel("eval cache handler profile ref"))?;
    }
    validate_refs(&input.policy_refs, "eval cache policy ref")?;
    validate_refs(&input.policy_export_refs, "eval cache policy export ref")?;
    validate_refs(&input.capability_refs, "eval cache capability ref")?;
    validate_refs(&input.revocation_refs, "eval cache revocation ref")?;
    validate_refs(&input.resource_refs, "eval cache resource ref")?;
    validate_refs(&input.effect_manifest_refs, "eval cache effect manifest ref")?;
    validate_refs(&input.provenance_refs, "eval cache provenance ref")?;
    validate_refs(&input.source_gate_refs, "eval cache source-gate ref")?;
    validate_refs(&input.evidence_refs, "eval cache evidence ref")?;
    validate_refs(&input.retention_refs, "eval cache retention ref")?;
    validate_refs(&input.compatibility_refs, "eval cache compatibility ref")?;
    validate_ref(&input.tool_ref, crate::codec::FieldLabel("eval cache tool ref"))?;
    validate_non_empty(&input.tool_version, crate::codec::FieldLabel("eval cache tool version"))?;
    validate_refs(&input.assumption_refs, "eval cache assumption ref")?;
    debug_assert!(!input.operation.is_empty());
    debug_assert!(!input.input_ref.is_empty());
    Ok(())
}

pub(in super::super) fn validate_value_input(input: &ValueInput) -> Result<()> {
    validate_tier(&input.tier)?;
    validate_status(&input.status)?;
    validate_refs(&input.dependency_refs, "eval cache value dependency ref")?;
    validate_refs(&input.policy_refs, "eval cache value policy ref")?;
    validate_refs(&input.evidence_refs, "eval cache value evidence ref")?;
    if input.tier == TIER_PRODUCTION_TRACE_ONLY {
        if input.status != STATUS_TRACE_ONLY {
            return Err(Failure::invalid_harness(
                "production-effectful trace-only cache values must use trace-only status",
            ));
        }
        if input.output.is_some() {
            return Err(Failure::invalid_harness(
                "production-effectful trace-only cache values cannot store semantic output",
            ));
        }
    }
    if input.status == STATUS_PASS && input.output.is_none() {
        return Err(Failure::invalid_harness("passing eval cache values require output"));
    }
    debug_assert!(!input.tier.is_empty());
    debug_assert!(!input.status.is_empty());
    Ok(())
}

pub(in super::super) fn validate_value_against_key(key: &Key, input: &ValueInput) -> Result<()> {
    if !input.dependency_refs.iter().all(|reference| key.dependency_refs.contains(reference)) {
        return Err(Failure::invalid_harness("eval cache value dependencies must be represented in key"));
    }
    if !input.policy_refs.iter().all(|reference| key.policy_refs.contains(reference)) {
        return Err(Failure::invalid_harness("eval cache value policy refs must be represented in key"));
    }
    if matches!(input.status.as_str(), STATUS_DENY | STATUS_ERROR) {
        if input.evidence_refs.is_empty() {
            return Err(Failure::invalid_harness("deterministic negative cache results require evidence refs"));
        }
        let key_ref_lists = [
            &key.evidence_refs,
            &key.assumption_refs,
            &key.policy_refs,
            &key.policy_export_refs,
            &key.capability_refs,
            &key.revocation_refs,
            &key.provenance_refs,
            &key.source_gate_refs,
        ];
        for evidence_ref in &input.evidence_refs {
            if !key_ref_lists.iter().any(|refs| refs.contains(evidence_ref)) {
                return Err(Failure::invalid_harness(
                    "negative cache result evidence refs must be represented in policy-aware key inputs",
                ));
            }
        }
    }
    debug_assert!(input.dependency_refs.iter().all(|reference| key.dependency_refs.contains(reference)));
    debug_assert!(input.policy_refs.iter().all(|reference| key.policy_refs.contains(reference)));
    Ok(())
}

pub(in super::super) fn validate_output_ref(output: &OutputRef) -> Result<()> {
    match output {
        OutputRef::None => Ok(()),
        OutputRef::Inline { output_ref, .. } => {
            validate_ref(output_ref, crate::codec::FieldLabel("eval cache inline output ref"))
        }
        OutputRef::ContentRef {
            manifest_ref,
            output_ref,
            ..
        } => {
            validate_ref(manifest_ref, crate::codec::FieldLabel("eval cache content manifest ref"))?;
            validate_ref(output_ref, crate::codec::FieldLabel("eval cache content output ref"))
        }
    }
}

pub(in super::super) fn validate_invalidate_input(input: &InvalidateInput) -> Result<()> {
    if let Some(key_ref) = input.key_ref.as_ref() {
        validate_ref(key_ref, crate::codec::FieldLabel("invalidate key ref"))?;
    }
    if let Some(dependency_ref) = input.dependency_ref.as_ref() {
        validate_ref(dependency_ref, crate::codec::FieldLabel("invalidate dependency ref"))?;
    }
    if let Some(policy_ref) = input.policy_ref.as_ref() {
        validate_ref(policy_ref, crate::codec::FieldLabel("invalidate policy ref"))?;
    }
    if let Some(capability_ref) = input.capability_ref.as_ref() {
        validate_ref(capability_ref, crate::codec::FieldLabel("invalidate capability ref"))?;
    }
    if let Some(revocation_ref) = input.revocation_ref.as_ref() {
        validate_ref(revocation_ref, crate::codec::FieldLabel("invalidate revocation ref"))?;
    }
    if let Some(operation) = input.operation.as_ref() {
        validate_operation(operation)?;
    }
    validate_refs(&input.apply_refs, "invalidate apply ref")?;
    crate::custody::validate_destructive_evidence(&input.retention_evidence)?;
    debug_assert!(input.operation.as_deref().is_none_or(|op| !op.is_empty()));
    debug_assert!(input.key_ref.as_deref().is_none_or(|key| !key.is_empty()));
    Ok(())
}

pub(in super::super) fn validate_operation(operation: &str) -> Result<()> {
    validate_non_empty(operation, crate::codec::FieldLabel("eval cache operation"))?;
    if operation.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_') {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "eval cache operation {operation} must use lowercase ascii, digits, '-' or '_'"
        )))
    }
}

pub(in super::super) fn validate_tier(tier: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        tier,
        &[
            TIER_PURE,
            TIER_SIMULATED,
            TIER_POLICY_CURRENT,
            TIER_PRODUCTION_TRACE_ONLY,
        ],
        molten_preserves_shell::FieldLabel("eval cache tier"),
    )
}

pub(in super::super) fn validate_status(status: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        status,
        &[STATUS_PASS, STATUS_DENY, STATUS_ERROR, STATUS_TRACE_ONLY],
        molten_preserves_shell::FieldLabel("eval cache status"),
    )
}

pub(in super::super) fn output_ref_value(output: &OutputRef) -> IoValue {
    record("output", vec![match output {
        OutputRef::None => record("none", Vec::new()),
        OutputRef::Inline {
            output_ref,
            length_bytes,
        } => record("inline", vec![string(output_ref), u64_value(*length_bytes)]),
        OutputRef::ContentRef {
            manifest_ref,
            output_ref,
            length_bytes,
        } => record("content-ref", vec![string(manifest_ref), string(output_ref), u64_value(*length_bytes)]),
    }])
}

pub(in super::super) fn parse_output_ref(value: &PreservesValue<IoValue>) -> Result<OutputRef> {
    let value = value_to_iovalue(value);
    let output = simple_record(&value, "output", 1)?;
    let payload = value_to_iovalue(&output[0]);
    if payload.collect_simple_record("none", Some(0)).is_some() {
        return Ok(OutputRef::None);
    }
    if let Some(inline) = payload.collect_simple_record("inline", Some(2)) {
        let output_ref = required_ref(&inline[0], "inline output ref")?;
        debug_assert!(!output_ref.is_empty());
        return Ok(OutputRef::Inline {
            output_ref,
            length_bytes: required_u64(&inline[1], "inline output length")?,
        });
    }
    if let Some(content) = payload.collect_simple_record("content-ref", Some(3)) {
        let manifest_ref = required_ref(&content[0], "content output manifest ref")?;
        debug_assert!(!manifest_ref.is_empty());
        return Ok(OutputRef::ContentRef {
            manifest_ref,
            output_ref: required_ref(&content[1], "content output ref")?,
            length_bytes: required_u64(&content[2], "content output length")?,
        });
    }
    Err(Failure::invalid_harness("eval cache output must be none, inline, or content-ref"))
}

pub(in super::super) fn refs_sequence(refs: &[String]) -> IoValue {
    molten_preserves_shell::refs_sequence(refs)
}

pub(in super::super) fn sorted_unique(refs: &[String]) -> Vec<String> {
    refs.iter().cloned().collect::<BtreeSet<_>>().into_iter().collect()
}

pub(in super::super) fn optional_ref_value(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_ref_value(value)
}

pub(in super::super) fn parse_optional_ref_value(value: &PreservesValue<IoValue>) -> Result<Option<String>> {
    molten_preserves_shell::parse_optional_ref_styled(
        value,
        "optional ref",
        molten_preserves_shell::ContentRefErrorStyle::MustBeCanonicalWithValue,
    )
}

pub(in super::super) fn record_string(value: &PreservesValue<IoValue>, label: &str) -> Result<String> {
    molten_preserves_shell::record_string_field(value, molten_preserves_shell::RecordField::same(label))
}

pub(in super::super) fn record_ref(value: &PreservesValue<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_ref(&record[0], label)
}

pub(in super::super) fn record_optional_ref(value: &PreservesValue<IoValue>, label: &str) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_optional_ref_value(&record[0])
}
