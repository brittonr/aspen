use super::super::*;

pub(in crate::narratives) fn ensure_count_at_most(actual: usize, maximum: usize, label: &str) -> Result<()> {
    if actual <= maximum {
        return Ok(());
    }
    Err(MoltenError::invalid_harness(format!("{label} count {actual} exceeds bound {maximum}")))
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
        .ok_or_else(|| MoltenError::invalid_harness(format!("{label} count overflow")))?;
    ensure_count_at_most(total, maximum, label)?;
    values.push_item(value);
    Ok(())
}

pub(in crate::narratives) fn validate_ref(value_ref: &str, field: &str) -> Result<()> {
    validate_content_ref(value_ref).map_err(|error| {
        MoltenError::invalid_harness(format!("{field} must be a canonical content ref, got {value_ref}: {error}"))
    })
}

pub(in crate::narratives) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    for value_ref in refs {
        validate_ref(value_ref, field)?;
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
