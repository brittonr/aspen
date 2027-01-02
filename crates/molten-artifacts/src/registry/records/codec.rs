use super::*;

pub fn artifact_value(input: ArtifactValueInput<'_>) -> Result<IoValue> {
    validate_kind(input.kind)?;
    validate_refs(input.schema_refs, "artifact schema ref")?;
    validate_refs(input.dependency_refs, "artifact dependency ref")?;
    if let Some(effect_manifest_ref) = input.effect_manifest_ref {
        validate_ref(effect_manifest_ref, molten_preserves_shell::FieldLabel("artifact effect manifest ref"))?;
    }
    validate_refs(input.policy_refs, "artifact policy ref")?;
    validate_refs(input.evidence_refs, "artifact evidence ref")?;
    debug_assert!(!input.kind.is_empty());
    debug_assert!(input.schema_refs.len() <= MAX_ARTIFACT_REF_LIST);
    Ok(record("artifact-v1", vec![
        string(molten_preserves_shell::ARTIFACT_SCHEMA),
        record("kind", vec![string(input.kind)]),
        record("domain", vec![string(domain_for_kind(input.kind))]),
        payload_value(input.payload)?,
        record("schemas", vec![refs_sequence(input.schema_refs)]),
        record("dependencies", vec![refs_sequence(input.dependency_refs)]),
        record("effects", vec![optional_ref_value(input.effect_manifest_ref)]),
        record("policy", vec![refs_sequence(input.policy_refs)]),
        record("evidence", vec![refs_sequence(input.evidence_refs)]),
        checks_value(&[
            "domain-separated-identity",
            "canonical-payload-ref",
            "explicit-dependency-edges",
            "names-are-metadata",
            "content-addressing-is-not-trust",
        ]),
    ]))
}

// r[impl molten.artifacts.canonical_id_receipts]
pub fn artifact_identity_receipt(input: &ArtifactIdentityInput<'_>) -> Result<ArtifactIdentityReceipt> {
    let diagnostics = artifact_identity_diagnostics(input)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let artifact_ref = if diagnostics.is_empty() {
        Some(
            input
                .artifact_ref
                .map_or_else(|| artifact_identity_ref(input), |artifact_ref| Ok(artifact_ref.to_string()))?,
        )
    } else {
        None
    };
    let value = artifact_identity_receipt_value(input, decision, artifact_ref.as_deref(), &diagnostics)?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert_eq!(artifact_ref.is_some(), diagnostics.is_empty());
    Ok(ArtifactIdentityReceipt {
        receipt_ref: canonical_hash(&value)?,
        decision: decision.to_string(),
        artifact_ref,
        diagnostics,
        value,
    })
}

pub fn parse_artifact_identity_receipt(value: &IoValue) -> Result<ArtifactIdentityReceipt> {
    let fields = value
        .collect_simple_record("artifact-identity-receipt-v1", Some(15))
        .ok_or_else(|| Failure::invalid_harness("expected <artifact-identity-receipt-v1 ...>"))?;
    require_schema(
        &fields[0],
        molten_preserves_shell::ARTIFACT_IDENTITY_RECEIPT_SCHEMA,
        molten_preserves_shell::FieldLabel("artifact identity receipt"),
    )?;
    let checks = parse_checks(&fields[14])?;
    require_check(
        &checks,
        "identity-is-not-authority",
        molten_preserves_shell::FieldLabel("artifact identity receipt"),
    )?;
    let diagnostics = record_strings(&fields[13], "diagnostics")?;
    debug_assert!(checks.iter().any(|check| check == "identity-is-not-authority"));
    debug_assert!(!checks.is_empty());
    Ok(ArtifactIdentityReceipt {
        receipt_ref: canonical_hash(value)?,
        decision: record_string(&fields[1], "decision")?,
        artifact_ref: record_optional_ref(&fields[6], "artifact-ref")?,
        diagnostics,
        value: value.clone(),
    })
}

pub fn parse_artifact_value(value: &IoValue) -> Result<ArtifactRecord> {
    let fields = value
        .collect_simple_record("artifact-v1", Some(10))
        .ok_or_else(|| Failure::invalid_harness("expected <artifact-v1 ...>"))?;
    require_schema(
        &fields[0],
        molten_preserves_shell::ARTIFACT_SCHEMA,
        molten_preserves_shell::FieldLabel("artifact"),
    )?;
    let kind = record_string(&fields[1], "kind")?;
    let domain = record_string(&fields[2], "domain")?;
    if domain != domain_for_kind(&kind) {
        return Err(Failure::invalid_harness(format!("artifact domain {domain} does not match kind {kind}")));
    }
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "domain-separated-identity", molten_preserves_shell::FieldLabel("artifact"))?;
    require_check(&checks, "names-are-metadata", molten_preserves_shell::FieldLabel("artifact"))?;
    debug_assert_eq!(domain, domain_for_kind(&kind));
    debug_assert!(checks.iter().any(|check| check == "domain-separated-identity"));
    Ok(ArtifactRecord {
        artifact_ref: canonical_hash(value)?,
        kind,
        domain,
        payload: parse_payload_ref(&fields[3])?,
        schema_refs: record_ref_sequence(&fields[4], "schemas")?,
        dependency_refs: record_ref_sequence(&fields[5], "dependencies")?,
        effect_manifest_ref: record_optional_ref(&fields[6], "effects")?,
        policy_refs: record_ref_sequence(&fields[7], "policy")?,
        evidence_refs: record_ref_sequence(&fields[8], "evidence")?,
        value: value.clone(),
    })
}
