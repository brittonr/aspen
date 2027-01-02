use super::types::*;
use super::vocab::*;
use crate::codec::*;
use crate::compatibility::*;
use crate::*;

pub fn normalize_shape(shape: &IoValue) -> Result<IoValue> {
    if let Some(fields) = shape.collect_simple_record("shape", None) {
        if fields.len() == 0 {
            return Err(Failure::invalid_harness("schema shape record requires kind"));
        }
        let kind = required_string(&fields[0], "shape kind")?;
        match kind.as_str() {
            "record" => normalize_record_shape(&fields),
            "field" => normalize_field_shape(&fields),
            "sequence" => normalize_unary_shape("sequence", &fields),
            "option" => normalize_unary_shape("option", &fields),
            "map" => normalize_binary_shape("map", &fields),
            "string" | "bytes" | "u64" | "i64" | "bool" | "symbol" | "any-preserves" => {
                if fields.len() != 1 {
                    return Err(Failure::invalid_harness(format!("shape {kind} expects no additional fields")));
                }
                Ok(record("shape", vec![string(kind)]))
            }
            other => Err(Failure::invalid_harness(format!("unsupported normalized schema shape kind {other}"))),
        }
    } else {
        Err(Failure::invalid_harness("expected <shape ...> normalized schema shape"))
    }
}

pub fn structural_fingerprint(shape: &IoValue) -> Result<(IoValue, String, String)> {
    let normalized = normalize_shape(shape)?;
    let normalized_shape_ref = canonical_hash(&normalized)?;
    let fingerprint = canonical_hash(&record("schema-structural-fingerprint-v1", vec![
        string(molten_preserves_shell::SCHEMA_STRUCTURAL_FINGERPRINT_SCHEMA),
        normalized.clone(),
    ]))?;
    Ok((normalized, normalized_shape_ref, fingerprint))
}

pub fn identity_value(input: &IdentityInput) -> Result<IoValue> {
    validate_mode(&input.mode)?;
    validate_ref(&input.schema_ref, molten_preserves_shell::FieldLabel("schema identity schema ref"))?;
    validate_refs(&input.metadata_refs, "schema identity metadata ref")?;
    validate_refs(&input.policy_refs, "schema identity policy ref")?;
    validate_refs(&input.evidence_refs, "schema identity evidence ref")?;
    if let Some(brand_ref) = input.brand_ref.as_ref() {
        validate_ref(brand_ref, molten_preserves_shell::FieldLabel("schema identity brand ref"))?;
    }
    if input.mode == MODE_BRANDED_STRUCTURAL && input.brand_ref.is_none() {
        return Err(Failure::invalid_harness("branded-structural schema identity requires brand ref"));
    }
    if input.mode != MODE_BRANDED_STRUCTURAL && input.brand_ref.is_some() {
        return Err(Failure::invalid_harness("only branded-structural schema identity may include brand ref"));
    }
    let (normalized_shape, normalized_shape_ref, fingerprint) = structural_fingerprint(&input.shape)?;
    debug_assert!(!normalized_shape_ref.is_empty());
    debug_assert!(!fingerprint.is_empty());
    Ok(record("schema-identity-v1", vec![
        string(molten_preserves_shell::SCHEMA_IDENTITY_SCHEMA),
        record("mode", vec![string(&input.mode)]),
        record("schema", vec![string(&input.schema_ref)]),
        record("shape", vec![string(&normalized_shape_ref), string(&fingerprint), normalized_shape]),
        record("brand", vec![optional_ref_value(input.brand_ref.as_deref())]),
        record("metadata", vec![refs_sequence(&input.metadata_refs)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("evidence", vec![refs_sequence(&input.evidence_refs)]),
        checks_value(&[
            "names-not-identity",
            "domain-separated-fingerprint",
            "unique-not-structural-by-default",
            "content-addressing-is-not-trust",
        ]),
    ]))
}

pub fn parse_identity(value: &IoValue) -> Result<Identity> {
    let fields = value
        .collect_simple_record("schema-identity-v1", Some(9))
        .ok_or_else(|| Failure::invalid_harness("expected <schema-identity-v1 ...>"))?;
    molten_preserves_shell::require_schema_field(
        &fields[0],
        molten_preserves_shell::SCHEMA_IDENTITY_SCHEMA,
        molten_preserves_shell::FieldLabel("schema identity"),
    )?;
    let mode =
        molten_preserves_shell::record_string_field(&fields[1], molten_preserves_shell::RecordField::same("mode"))?;
    validate_mode(&mode)?;
    let shape_record = value_to_iovalue(&fields[3]);
    let shape_fields = simple_record(&shape_record, "shape", 3)?;
    let normalized_shape_ref = required_ref(&shape_fields[0], "normalized shape ref")?;
    let fingerprint = required_ref(&shape_fields[1], "structural fingerprint")?;
    let normalized = value_to_iovalue(&shape_fields[2]);
    let (_normalized, actual_shape_ref, actual_fingerprint) = structural_fingerprint(&normalized)?;
    if actual_shape_ref != normalized_shape_ref || actual_fingerprint != fingerprint {
        return Err(Failure::invalid_harness("schema identity shape fingerprint mismatch"));
    }
    let checks = parse_checks(&fields[8])?;
    molten_preserves_shell::require_check_name(
        &checks,
        "names-not-identity",
        molten_preserves_shell::FieldLabel("schema identity"),
    )?;
    let brand_ref = record_optional_ref(&fields[4], "brand")?;
    if mode == MODE_BRANDED_STRUCTURAL && brand_ref.is_none() {
        return Err(Failure::invalid_harness("branded-structural schema identity missing brand ref"));
    }
    if mode != MODE_BRANDED_STRUCTURAL && brand_ref.is_some() {
        return Err(Failure::invalid_harness("non-branded schema identity includes brand ref"));
    }
    debug_assert_eq!(actual_shape_ref, normalized_shape_ref);
    debug_assert_eq!(actual_fingerprint, fingerprint);
    Ok(Identity {
        identity_ref: canonical_hash(value)?,
        mode,
        schema_ref: record_ref(&fields[2], "schema")?,
        normalized_shape_ref,
        structural_fingerprint: fingerprint,
        brand_ref,
        metadata_refs: record_ref_sequence(&fields[5], "metadata")?,
        policy_refs: record_ref_sequence(&fields[6], "policy")?,
        evidence_refs: record_ref_sequence(&fields[7], "evidence")?,
        value: value.clone(),
    })
}

pub fn alias_value(input: &AliasInput) -> Result<IoValue> {
    validate_ref(&input.from_schema_ref, molten_preserves_shell::FieldLabel("schema alias from ref"))?;
    validate_ref(&input.to_schema_ref, molten_preserves_shell::FieldLabel("schema alias to ref"))?;
    molten_preserves_shell::require_allowed_value(
        &input.scope,
        &["storage", "effect", "protocol", "policy", "global-local-fixture"],
        molten_preserves_shell::FieldLabel("schema alias scope"),
    )?;
    validate_refs(&input.policy_refs, "schema alias policy ref")?;
    validate_refs(&input.evidence_refs, "schema alias evidence ref")?;
    debug_assert!(!input.from_schema_ref.is_empty());
    debug_assert!(!input.to_schema_ref.is_empty());
    Ok(record("schema-alias-v1", vec![
        string(molten_preserves_shell::SCHEMA_ALIAS_SCHEMA),
        record("from", vec![string(&input.from_schema_ref)]),
        record("to", vec![string(&input.to_schema_ref)]),
        record("scope", vec![string(&input.scope)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("evidence", vec![refs_sequence(&input.evidence_refs)]),
        checks_value(&["alias-is-not-name", "directional-alias", "policy-admission-required"]),
    ]))
}

pub fn parse_alias(value: &IoValue) -> Result<Alias> {
    let fields = value
        .collect_simple_record("schema-alias-v1", Some(7))
        .ok_or_else(|| Failure::invalid_harness("expected <schema-alias-v1 ...>"))?;
    molten_preserves_shell::require_schema_field(
        &fields[0],
        molten_preserves_shell::SCHEMA_ALIAS_SCHEMA,
        molten_preserves_shell::FieldLabel("schema alias"),
    )?;
    let checks = parse_checks(&fields[6])?;
    molten_preserves_shell::require_check_name(
        &checks,
        "alias-is-not-name",
        molten_preserves_shell::FieldLabel("schema alias"),
    )?;
    let scope =
        molten_preserves_shell::record_string_field(&fields[3], molten_preserves_shell::RecordField::same("scope"))?;
    molten_preserves_shell::require_allowed_value(
        &scope,
        &["storage", "effect", "protocol", "policy", "global-local-fixture"],
        molten_preserves_shell::FieldLabel("schema alias scope"),
    )?;
    debug_assert_eq!(fields.len(), 7);
    debug_assert!(!scope.is_empty());
    Ok(Alias {
        alias_ref: canonical_hash(value)?,
        from_schema_ref: record_ref(&fields[1], "from")?,
        to_schema_ref: record_ref(&fields[2], "to")?,
        scope,
        policy_refs: record_ref_sequence(&fields[4], "policy")?,
        evidence_refs: record_ref_sequence(&fields[5], "evidence")?,
        value: value.clone(),
    })
}

pub fn compatibility_decision_value(input: &CompatibilityInput) -> Result<IoValue> {
    validate_refs(&input.policy_refs, "schema compatibility policy ref")?;
    validate_refs(&input.evidence_refs, "schema compatibility evidence ref")?;
    if let Some(migration_ref) = input.migration_ref.as_ref() {
        validate_ref(migration_ref, molten_preserves_shell::FieldLabel("schema compatibility migration ref"))?;
    }
    let decision = evaluate_decision(input)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!input.expected.schema_ref.is_empty());
    Ok(record("schema-compatibility-v1", vec![
        string(molten_preserves_shell::SCHEMA_COMPATIBILITY_SCHEMA),
        record("decision", vec![string(&decision)]),
        schema_identity_record("expected", &input.expected),
        schema_identity_record("actual", &input.actual),
        record("alias", vec![optional_ref_value(
            input.alias.as_ref().map(|alias| alias.alias_ref.as_str()),
        )]),
        record("migration", vec![optional_ref_value(input.migration_ref.as_deref())]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("evidence", vec![refs_sequence(&input.evidence_refs)]),
        checks_value(&[
            "unique-not-structural-by-default",
            "alias-is-explicit",
            "migration-is-explicit",
            "policy-denial-wins",
        ]),
    ]))
}
