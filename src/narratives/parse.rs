use super::*;

pub fn parse_markdown(source: &str, input: &TranscriptParseInput) -> Result<TranscriptArtifact> {
    validate_parse_input(input)?;
    let source_ref = canonical_hash(&string(source))?;
    let stanzas = parse_markdown_stanzas(source)?;
    let stanza_values = stanzas.iter().map(|stanza| stanza.value.clone()).collect::<Vec<_>>();
    let dependency_refs = sorted_unique(&input.dependency_refs);
    let artifact_refs = sorted_unique(&input.artifact_refs);
    let schema_refs = sorted_unique(&input.schema_refs);
    let resource_refs = sorted_unique(&input.resource_refs);
    let effect_manifest_refs = sorted_unique(&input.effect_manifest_refs);
    let resolution_refs = sorted_unique(&input.resolution_refs);
    let dependency_closure_hash = match input.dependency_closure_hash.as_ref() {
        Some(hash) => hash.clone(),
        None => canonical_hash(&record("transcript-dependency-closure-v1", vec![refs_sequence(
            &transcript_dependency_binding_refs(input, &stanzas)?,
        )]))?,
    };
    debug_assert!(!source_ref.is_empty());
    debug_assert!(!dependency_closure_hash.is_empty());
    let value = record("transcript-artifact-v1", vec![
        string(TRANSCRIPT_ARTIFACT_SCHEMA),
        record("source", vec![string(&source_ref)]),
        record("stanzas", vec![sequence(stanza_values)]),
        record("dependencies", vec![string(&dependency_closure_hash), refs_sequence(&dependency_refs)]),
        record("artifacts", vec![refs_sequence(&artifact_refs)]),
        record("schemas", vec![refs_sequence(&schema_refs)]),
        record("handler-profile", vec![optional_ref_value(input.handler_profile_ref.as_deref())]),
        record("policy", vec![refs_sequence(&sorted_unique(&input.policy_refs))]),
        record("capability", vec![refs_sequence(&sorted_unique(&input.capability_refs))]),
        record("resources", vec![refs_sequence(&resource_refs)]),
        record("effects", vec![refs_sequence(&effect_manifest_refs)]),
        record("revocation", vec![refs_sequence(&sorted_unique(&input.revocation_refs))]),
        record("seed", vec![optional_ref_value(input.seed_ref.as_deref())]),
        record("logical-time", vec![optional_u64_value(input.logical_time)]),
        record("expected", vec![refs_sequence(&sorted_unique(&input.expected_refs))]),
        record("resolutions", vec![refs_sequence(&resolution_refs)]),
        checks_value(&[
            "bounded-stanzas",
            "canonical-source-identity",
            "exact-ref-bindings",
            "profile-seed-effect-resource-bound",
            "no-ambient-identity",
            "no-ucm-compat",
        ]),
    ]);
    parse_transcript_artifact(&value)
}

pub fn parse_transcript_artifact(value: &IoValue) -> Result<TranscriptArtifact> {
    let fields = value
        .collect_simple_record("transcript-artifact-v1", None)
        .ok_or_else(|| Failure::invalid_harness("expected <transcript-artifact-v1 ...>"))?;
    let field_count = fields.fields_iter().count();
    if field_count != TRANSCRIPT_ARTIFACT_FIELD_COUNT && field_count != TRANSCRIPT_ARTIFACT_LEGACY_FIELD_COUNT {
        return Err(Failure::invalid_harness(format!("transcript artifact field count {field_count} is unsupported")));
    }
    require_schema(&fields[0], TRANSCRIPT_ARTIFACT_SCHEMA, crate::codec::FieldLabel("transcript artifact"))?;
    let deps = value_to_iovalue(&fields[3]);
    let dep_fields = simple_record(&deps, "dependencies", 2)?;
    let stanzas = record_sequence(&fields[2], "stanzas")?
        .iter()
        .map(|stanza| parse_transcript_stanza(&value_to_iovalue(stanza)))
        .collect::<Result<Vec<_>>>()?;
    let checks_index = field_count.saturating_sub(1);
    let checks = parse_checks(&fields[checks_index])?;
    require_check(&checks, "no-ambient-identity", crate::codec::FieldLabel("transcript artifact"))?;
    debug_assert!(!checks.is_empty());
    debug_assert!(checks_index < field_count);
    let is_legacy = field_count == TRANSCRIPT_ARTIFACT_LEGACY_FIELD_COUNT;
    Ok(TranscriptArtifact {
        transcript_ref: canonical_hash(value)?,
        source_ref: record_ref(&fields[1], "source")?,
        stanzas,
        dependency_closure_hash: required_ref(&dep_fields[0], "dependency closure hash")?,
        dependency_refs: parse_ref_sequence_value(&dep_fields[1], "dependency refs")?,
        artifact_refs: if is_legacy {
            Vec::new()
        } else {
            record_ref_sequence(&fields[4], "artifacts")?
        },
        schema_refs: if is_legacy {
            Vec::new()
        } else {
            record_ref_sequence(&fields[5], "schemas")?
        },
        handler_profile_ref: record_optional_ref(&fields[if is_legacy { 4 } else { 6 }], "handler-profile")?,
        policy_refs: record_ref_sequence(&fields[if is_legacy { 5 } else { 7 }], "policy")?,
        capability_refs: record_ref_sequence(&fields[if is_legacy { 6 } else { 8 }], "capability")?,
        resource_refs: if is_legacy {
            Vec::new()
        } else {
            record_ref_sequence(&fields[9], "resources")?
        },
        effect_manifest_refs: if is_legacy {
            Vec::new()
        } else {
            record_ref_sequence(&fields[10], "effects")?
        },
        revocation_refs: record_ref_sequence(&fields[if is_legacy { 7 } else { 11 }], "revocation")?,
        seed_ref: record_optional_ref(&fields[if is_legacy { 8 } else { 12 }], "seed")?,
        logical_time: if is_legacy {
            None
        } else {
            record_optional_u64(&fields[13], "logical-time")?
        },
        expected_refs: record_ref_sequence(&fields[if is_legacy { 9 } else { 14 }], "expected")?,
        resolution_refs: if is_legacy {
            Vec::new()
        } else {
            record_ref_sequence(&fields[15], "resolutions")?
        },
        value: value.clone(),
    })
}

pub(super) fn extend_transcript_parse_refs(
    input: &TranscriptParseInput,
    refs: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    extend_cloned_refs(refs, &input.dependency_refs, "transcript dependency ref")?;
    extend_cloned_refs(refs, &input.artifact_refs, "transcript artifact ref")?;
    extend_cloned_refs(refs, &input.schema_refs, "transcript schema ref")?;
    extend_cloned_refs(refs, &input.policy_refs, "transcript policy ref")?;
    extend_cloned_refs(refs, &input.capability_refs, "transcript capability ref")?;
    extend_cloned_refs(refs, &input.resource_refs, "transcript resource ref")?;
    extend_cloned_refs(refs, &input.effect_manifest_refs, "transcript effect manifest ref")?;
    extend_cloned_refs(refs, &input.revocation_refs, "transcript revocation ref")?;
    extend_cloned_refs(refs, &input.expected_refs, "transcript expected ref")?;
    extend_cloned_refs(refs, &input.resolution_refs, "transcript resolution ref")?;
    if let Some(handler) = input.handler_profile_ref.as_ref() {
        push_ref(refs, handler.clone(), "transcript handler profile ref")?;
    }
    if let Some(seed) = input.seed_ref.as_ref() {
        push_ref(refs, seed.clone(), "transcript seed ref")?;
    }
    if let Some(logical_time_ref) = transcript_logical_time_ref(input.logical_time)? {
        push_ref(refs, logical_time_ref, "transcript logical time ref")?;
    }
    debug_assert!(refs.item_count() <= MAX_TRANSCRIPT_SEQUENCE_ITEMS);
    debug_assert!(input.logical_time.is_none() || refs.item_count() > 0);
    Ok(())
}

pub(super) fn extend_cloned_refs(
    refs: &mut impl crate::bounded::VecSink<String>,
    values: &[String],
    field: &str,
) -> Result<()> {
    for value in values {
        push_ref(refs, value.clone(), field)?;
    }
    Ok(())
}

pub(super) fn push_ref(refs: &mut impl crate::bounded::VecSink<String>, value_ref: String, field: &str) -> Result<()> {
    validate_ref(&value_ref, crate::codec::FieldLabel(field))?;
    push_bounded(refs, value_ref, MAX_TRANSCRIPT_SEQUENCE_ITEMS, field)
}

pub(super) fn transcript_logical_time_ref(logical_time: Option<u64>) -> Result<Option<String>> {
    logical_time
        .map(|value| canonical_hash(&record("transcript-logical-time-v1", vec![u64_value(value)])))
        .transpose()
}

pub(super) fn effective_handler_profile_ref(transcript: &TranscriptArtifact) -> Result<String> {
    match transcript.handler_profile_ref.as_ref() {
        Some(handler_profile_ref) => Ok(handler_profile_ref.clone()),
        None => default_handler_profile_ref(),
    }
}

fn default_handler_profile_ref() -> Result<String> {
    canonical_hash(&record("transcript-default-handler-profile", vec![string("deterministic-local")]))
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    if matches!(decision, DECISION_PASS | DECISION_DENY | DECISION_ERROR | DECISION_SKIP | DECISION_KNOWN_BUG) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("unsupported transcript decision {decision}")))
    }
}
