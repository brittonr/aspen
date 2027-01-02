use super::codec::*;
use super::*;

pub fn parse_admission(value: &IoValue) -> Result<Compatibility> {
    let fields = value
        .collect_simple_record("schema-compatibility-v1", Some(9))
        .ok_or_else(|| Failure::invalid_harness("expected <schema-compatibility-v1 ...>"))?;
    molten_preserves_shell::require_schema_field(
        &fields[0],
        molten_preserves_shell::SCHEMA_COMPATIBILITY_SCHEMA,
        molten_preserves_shell::FieldLabel("schema compatibility"),
    )?;
    let checks = parse_checks(&fields[8])?;
    molten_preserves_shell::require_check_name(
        &checks,
        "unique-not-structural-by-default",
        molten_preserves_shell::FieldLabel("schema compatibility"),
    )?;
    let expected = parse_schema_identity(&fields[2], "expected")?;
    let actual = parse_schema_identity(&fields[3], "actual")?;
    debug_assert_eq!(fields.len(), 9);
    debug_assert!(!expected.1.is_empty());
    Ok(Compatibility {
        compatibility_ref: canonical_hash(value)?,
        decision: molten_preserves_shell::record_string_field(
            &fields[1],
            molten_preserves_shell::RecordField::same("decision"),
        )?,
        expected_identity_ref: expected.0,
        expected_schema_ref: expected.1,
        actual_identity_ref: actual.0,
        actual_schema_ref: actual.1,
        alias_ref: record_optional_ref(&fields[4], "alias")?,
        migration_ref: record_optional_ref(&fields[5], "migration")?,
        value: value.clone(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaComparison<'a> {
    pub expected_schema_ref: &'a str,
    pub actual_schema_ref: &'a str,
}

pub fn admits_storage(value: &IoValue, comparison: SchemaComparison<'_>) -> Result<bool> {
    admits_scope(value, comparison, "typed storage request")
}

pub fn admits_protocol_payload(value: &IoValue, comparison: SchemaComparison<'_>) -> Result<bool> {
    admits_scope(value, comparison, "protocol payload request")
}

pub fn admits_effect_schema(value: &IoValue, comparison: SchemaComparison<'_>) -> Result<bool> {
    admits_scope(value, comparison, "effect schema request")
}

pub fn admits_policy_contract_schema(value: &IoValue, comparison: SchemaComparison<'_>) -> Result<bool> {
    admits_scope(value, comparison, "policy contract schema request")
}

fn admits_scope(value: &IoValue, comparison: SchemaComparison<'_>, context: &str) -> Result<bool> {
    let parsed = parse_admission(value)?;
    if parsed.expected_schema_ref != comparison.expected_schema_ref
        || parsed.actual_schema_ref != comparison.actual_schema_ref
    {
        return Err(Failure::invalid_harness(format!("schema compatibility refs do not match {context}")));
    }
    Ok(matches!(
        parsed.decision.as_str(),
        DECISION_EXACT_ARTIFACT_MATCH
            | DECISION_STRUCTURAL_MATCH
            | DECISION_BRAND_MATCH
            | DECISION_ADMITTED_ALIAS
            | DECISION_MIGRATION_AVAILABLE
    ))
}

pub fn admission_receipt_value(operation: &str, compatibility_value: &IoValue) -> Result<IoValue> {
    validate_non_empty(operation, molten_preserves_shell::FieldLabel("schema compatibility receipt operation"))?;
    let compatibility = parse_admission(compatibility_value)?;
    let decision = if matches!(
        compatibility.decision.as_str(),
        DECISION_EXACT_ARTIFACT_MATCH
            | DECISION_STRUCTURAL_MATCH
            | DECISION_BRAND_MATCH
            | DECISION_ADMITTED_ALIAS
            | DECISION_MIGRATION_AVAILABLE
    ) {
        "pass"
    } else {
        "deny"
    };
    debug_assert!(!operation.is_empty());
    debug_assert!(matches!(decision, "pass" | "deny"));
    Ok(record("schema-compatibility-receipt-v1", vec![
        string(molten_preserves_shell::SCHEMA_COMPATIBILITY_RECEIPT_SCHEMA),
        record("operation", vec![string(operation)]),
        record("decision", vec![string(decision)]),
        record("compatibility", vec![string(&compatibility.compatibility_ref)]),
        record("expected-schema", vec![string(&compatibility.expected_schema_ref)]),
        record("actual-schema", vec![string(&compatibility.actual_schema_ref)]),
        checks_value(&["schema-compatibility-recorded", "policy-denial-wins"]),
    ]))
}

pub fn parse_admission_receipt(value: &IoValue) -> Result<CompatibilityReceipt> {
    let fields = value
        .collect_simple_record("schema-compatibility-receipt-v1", Some(7))
        .ok_or_else(|| Failure::invalid_harness("expected <schema-compatibility-receipt-v1 ...>"))?;
    molten_preserves_shell::require_schema_field(
        &fields[0],
        molten_preserves_shell::SCHEMA_COMPATIBILITY_RECEIPT_SCHEMA,
        molten_preserves_shell::FieldLabel("schema compatibility receipt"),
    )?;
    let checks = parse_checks(&fields[6])?;
    molten_preserves_shell::require_check_name(
        &checks,
        "schema-compatibility-recorded",
        molten_preserves_shell::FieldLabel("schema compatibility receipt"),
    )?;
    debug_assert_eq!(fields.len(), 7);
    debug_assert!(!checks.is_empty());
    Ok(CompatibilityReceipt {
        receipt_ref: canonical_hash(value)?,
        operation: molten_preserves_shell::record_string_field(
            &fields[1],
            molten_preserves_shell::RecordField::same("operation"),
        )?,
        decision: molten_preserves_shell::record_string_field(
            &fields[2],
            molten_preserves_shell::RecordField::same("decision"),
        )?,
        compatibility_ref: record_ref(&fields[3], "compatibility")?,
        value: value.clone(),
    })
}

pub fn search_registry_by_fingerprint_with_chunk_store(
    registry_root: &std::path::Path,
    fingerprint: &str,
    chunk_store: &impl molten_artifacts::ArtifactChunkStore,
) -> Result<Vec<Identity>> {
    validate_ref(fingerprint, molten_preserves_shell::FieldLabel("schema structural fingerprint"))?;
    let mut matches = Vec::new();
    for artifact in molten_artifacts::list_entries(registry_root, Some("schema-identity"))? {
        let payload =
            molten_artifacts::read_payload_with_chunk_store(registry_root, &artifact.artifact_ref, chunk_store)?;
        if let Ok(identity) = parse_identity(&payload)
            && identity.structural_fingerprint == fingerprint
        {
            molten_preserves_shell::push_bounded(&mut matches, identity, MAX_SEARCH_MATCHES, "schema search matches")?;
        }
    }
    matches.sort_by(|left, right| left.identity_ref.cmp(&right.identity_ref));
    Ok(matches)
}

pub(super) fn evaluate_decision(input: &CompatibilityInput) -> Result<String> {
    if input.deny_by_policy {
        return Ok(DECISION_DENIED_BY_POLICY.to_string());
    }
    if input.expected.schema_ref == input.actual.schema_ref {
        return Ok(DECISION_EXACT_ARTIFACT_MATCH.to_string());
    }
    let is_alias_admitted = input.alias.as_ref().is_some_and(|alias| {
        let is_refs_matched =
            alias.from_schema_ref == input.actual.schema_ref && alias.to_schema_ref == input.expected.schema_ref;
        let is_scope_allowed =
            matches!(alias.scope.as_str(), "storage" | "effect" | "protocol" | "policy" | "global-local-fixture");
        is_refs_matched && is_scope_allowed
    });
    if is_alias_admitted {
        return Ok(DECISION_ADMITTED_ALIAS.to_string());
    }
    if input.expected.mode == MODE_STRUCTURAL
        && input.actual.mode == MODE_STRUCTURAL
        && input.expected.structural_fingerprint == input.actual.structural_fingerprint
    {
        return Ok(DECISION_STRUCTURAL_MATCH.to_string());
    }
    let is_both_branded =
        input.expected.mode == MODE_BRANDED_STRUCTURAL && input.actual.mode == MODE_BRANDED_STRUCTURAL;
    let is_brand_and_shape_matched = input.expected.brand_ref == input.actual.brand_ref
        && input.expected.structural_fingerprint == input.actual.structural_fingerprint;
    if is_both_branded && is_brand_and_shape_matched {
        return Ok(DECISION_BRAND_MATCH.to_string());
    }
    if input.migration_ref.is_some() {
        return Ok(DECISION_MIGRATION_AVAILABLE.to_string());
    }
    debug_assert!(!input.deny_by_policy);
    debug_assert_ne!(input.expected.schema_ref, input.actual.schema_ref);
    Ok(DECISION_MISMATCH_REQUIRES_MIGRATION.to_string())
}

pub(super) fn normalize_record_shape(fields: &Record<Value<IoValue>>) -> Result<IoValue> {
    if fields.len() != 3 {
        return Err(Failure::invalid_harness("record shape expects label and field sequence"));
    }
    let label = required_string(&fields[1], "record shape label")?;
    let field_items = required_sequence(&fields[2], "record shape fields")?;
    let mut normalized_fields = Vec::with_capacity(field_items.len());
    for field in field_items.iter() {
        normalized_fields.push(normalize_shape(&value_to_iovalue(field))?);
    }
    normalized_fields.sort_by_key(|field| canonical_hash(field).unwrap_or_else(|_| String::new()));
    Ok(record("shape", vec![string("record"), string(label), sequence(normalized_fields)]))
}

pub(super) fn normalize_field_shape(fields: &Record<Value<IoValue>>) -> Result<IoValue> {
    if fields.len() != 3 {
        return Err(Failure::invalid_harness("field shape expects name and nested shape"));
    }
    Ok(record("shape", vec![
        string("field"),
        required_string(&fields[1], "field shape name").map(string)?,
        normalize_shape(&value_to_iovalue(&fields[2]))?,
    ]))
}

pub(super) fn normalize_unary_shape(kind: &'static str, fields: &Record<Value<IoValue>>) -> Result<IoValue> {
    if fields.len() != 2 {
        return Err(Failure::invalid_harness(format!("{kind} shape expects one nested shape")));
    }
    Ok(record("shape", vec![string(kind), normalize_shape(&value_to_iovalue(&fields[1]))?]))
}

pub(super) fn normalize_binary_shape(kind: &'static str, fields: &Record<Value<IoValue>>) -> Result<IoValue> {
    if fields.len() != 3 {
        return Err(Failure::invalid_harness(format!("{kind} shape expects two nested shapes")));
    }
    Ok(record("shape", vec![
        string(kind),
        normalize_shape(&value_to_iovalue(&fields[1]))?,
        normalize_shape(&value_to_iovalue(&fields[2]))?,
    ]))
}

pub(super) fn schema_identity_record(label: &'static str, identity: &Identity) -> IoValue {
    record(label, vec![
        string(&identity.identity_ref),
        string(&identity.schema_ref),
        string(&identity.mode),
        string(&identity.structural_fingerprint),
        optional_ref_value(identity.brand_ref.as_deref()),
    ])
}

fn parse_schema_identity(value: &Value<IoValue>, label: &str) -> Result<(String, String)> {
    let value = value_to_iovalue(value);
    let fields = simple_record(&value, label, 5)?;
    Ok((
        required_ref(&fields[0], "compatibility identity ref")?,
        required_ref(&fields[1], "compatibility schema ref")?,
    ))
}

pub(super) fn validate_mode(mode: &str) -> Result<()> {
    molten_preserves_shell::require_allowed_value(
        mode,
        &[MODE_STRUCTURAL, MODE_UNIQUE, MODE_BRANDED_STRUCTURAL],
        molten_preserves_shell::FieldLabel("schema identity mode"),
    )
}

pub(super) fn refs_sequence(refs: &[String]) -> IoValue {
    molten_preserves_shell::refs_sequence(refs)
}

pub(super) fn optional_ref_value(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_ref_value(value)
}

pub(super) fn record_ref(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_ref(&record[0], label)
}

pub(super) fn record_optional_ref(value: &Value<IoValue>, label: &str) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    molten_preserves_shell::parse_optional_ref_styled(
        &record[0],
        "optional ref",
        molten_preserves_shell::ContentRefErrorStyle::MustBeCanonicalWithValue,
    )
}

pub(super) fn record_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_ref_sequence_value(&record[0], label)
}
