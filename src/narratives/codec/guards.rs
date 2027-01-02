use super::super::*;

pub(in crate::narratives) fn ensure_count_at_most(bound: crate::bounded::CountBound, label: &str) -> Result<()> {
    if bound.count <= bound.maximum {
        return Ok(());
    }
    Err(Failure::invalid_harness(format!("{label} count {} exceeds bound {}", bound.count, bound.maximum)))
}

pub(in crate::narratives) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> Result<()> {
    let total = values
        .item_count()
        .checked_add(1)
        .ok_or_else(|| Failure::invalid_harness(format!("{label} count overflow")))?;
    ensure_count_at_most(crate::bounded::CountBound { count: total, maximum }, label)?;
    values.push_item(value);
    Ok(())
}

pub(in crate::narratives) fn validate_ref(value_ref: &str, field: crate::codec::FieldLabel<'_>) -> Result<()> {
    validate_content_ref(value_ref).map_err(|error| {
        Failure::invalid_harness(format!("{} must be a canonical content ref, got {value_ref}: {error}", field.0))
    })
}

pub(in crate::narratives) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    for value_ref in refs {
        validate_ref(value_ref, crate::codec::FieldLabel(field))?;
    }
    Ok(())
}

pub(in crate::narratives) fn transcript_dependency_binding_refs(
    input: &TranscriptParseInput,
    stanzas: &[TranscriptStanza],
) -> Result<Vec<String>> {
    let mut refs = Vec::new();
    extend_transcript_parse_refs(input, &mut refs)?;
    for stanza in stanzas {
        extend_cloned_refs(&mut refs, &stanza.declared_refs, "transcript stanza declared ref")?;
    }
    Ok(sorted_unique(&refs))
}

pub(in crate::narratives) fn transcript_all_binding_refs(transcript: &TranscriptArtifact) -> Result<Vec<String>> {
    let mut refs = Vec::new();
    extend_cloned_refs(&mut refs, &transcript.dependency_refs, "transcript dependency ref")?;
    extend_cloned_refs(&mut refs, &transcript.artifact_refs, "transcript artifact ref")?;
    extend_cloned_refs(&mut refs, &transcript.schema_refs, "transcript schema ref")?;
    extend_cloned_refs(&mut refs, &transcript.policy_refs, "transcript policy ref")?;
    extend_cloned_refs(&mut refs, &transcript.capability_refs, "transcript capability ref")?;
    extend_cloned_refs(&mut refs, &transcript.resource_refs, "transcript resource ref")?;
    extend_cloned_refs(&mut refs, &transcript.effect_manifest_refs, "transcript effect manifest ref")?;
    extend_cloned_refs(&mut refs, &transcript.revocation_refs, "transcript revocation ref")?;
    extend_cloned_refs(&mut refs, &transcript.expected_refs, "transcript expected ref")?;
    extend_cloned_refs(&mut refs, &transcript.resolution_refs, "transcript resolution ref")?;
    for stanza in &transcript.stanzas {
        extend_cloned_refs(&mut refs, &stanza.declared_refs, "transcript stanza declared ref")?;
    }
    push_ref(&mut refs, effective_handler_profile_ref(transcript)?, "transcript handler profile ref")?;
    if let Some(seed) = transcript.seed_ref.as_ref() {
        push_ref(&mut refs, seed.clone(), "transcript seed ref")?;
    }
    if let Some(logical_time_ref) = transcript_logical_time_ref(transcript.logical_time)? {
        push_ref(&mut refs, logical_time_ref, "transcript logical time ref")?;
    }
    debug_assert!(!refs.is_empty());
    debug_assert!(refs.len() <= MAX_TRANSCRIPT_SEQUENCE_ITEMS);
    Ok(sorted_unique(&refs))
}

pub(in crate::narratives) fn transcript_cache_dependency_refs(transcript: &TranscriptArtifact) -> Result<Vec<String>> {
    let mut refs = Vec::new();
    extend_cloned_refs(&mut refs, &transcript.dependency_refs, "transcript dependency ref")?;
    extend_cloned_refs(&mut refs, &transcript.artifact_refs, "transcript artifact ref")?;
    extend_cloned_refs(&mut refs, &transcript.schema_refs, "transcript schema ref")?;
    extend_cloned_refs(&mut refs, &transcript.resource_refs, "transcript resource ref")?;
    extend_cloned_refs(&mut refs, &transcript.effect_manifest_refs, "transcript effect manifest ref")?;
    extend_cloned_refs(&mut refs, &transcript.resolution_refs, "transcript resolution ref")?;
    for stanza in &transcript.stanzas {
        extend_cloned_refs(&mut refs, &stanza.declared_refs, "transcript stanza declared ref")?;
    }
    Ok(sorted_unique(&refs))
}
