//! Redaction markers: the value that stands in for redacted material, bound to its commitment,
//! path, policy, and receipt.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

const CHECKS: [&str; 3] = ["safe-commitment-bound", "receipt-bound", "plaintext-omitted"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionMarkerInput {
    pub reason: String,
    pub commitment_ref: String,
    pub schema_ref: String,
    pub path_ref: String,
    pub policy_refs: Vec<String>,
    pub receipt_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionMarker {
    pub marker_ref: String,
    pub reason: String,
    pub commitment_ref: String,
    pub schema_ref: String,
    pub path_ref: String,
    pub policy_refs: Vec<String>,
    pub receipt_ref: String,
    pub value: PackedValue,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn redaction_marker_value(input: &RedactionMarkerInput) -> Result<PackedValue> {
    Vocabulary::RedactionReason.validate(&input.reason)?;
    validate_ref(&input.commitment_ref, molten_preserves_core::view::FieldLabel("redaction marker commitment"))?;
    validate_ref(&input.schema_ref, molten_preserves_core::view::FieldLabel("redaction marker schema"))?;
    validate_ref(&input.path_ref, molten_preserves_core::view::FieldLabel("redaction marker path"))?;
    validate_refs(&input.policy_refs, "redaction marker policy")?;
    validate_ref(&input.receipt_ref, molten_preserves_core::view::FieldLabel("redaction marker receipt"))?;
    Ok(record("redaction-marker-v1", vec![
        string(SECRET_REDACTION_MARKER_SCHEMA),
        record("reason", vec![string(&input.reason)]),
        record("commitment", vec![string(&input.commitment_ref)]),
        record("schema", vec![string(&input.schema_ref)]),
        record("path", vec![string(&input.path_ref)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("receipt", vec![string(&input.receipt_ref)]),
        checks_value(&CHECKS.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_redaction_marker(value: &PackedValue) -> Result<RedactionMarker> {
    let fields = fields_of(value, "redaction-marker-v1", 8)?;
    require_schema(
        &fields[0],
        SECRET_REDACTION_MARKER_SCHEMA,
        molten_preserves_core::view::FieldLabel("redaction marker"),
    )?;
    let reason = read_string(&fields[1], "reason", molten_preserves_core::view::FieldLabel("redaction reason"))?;
    Vocabulary::RedactionReason.validate(&reason)?;
    let commitment_ref =
        read_ref(&fields[2], "commitment", molten_preserves_core::view::FieldLabel("redaction commitment"))?;
    let schema_ref = read_ref(&fields[3], "schema", molten_preserves_core::view::FieldLabel("redaction schema"))?;
    let path_ref = read_ref(&fields[4], "path", molten_preserves_core::view::FieldLabel("redaction path"))?;
    let policy_refs = read_refs(&fields[5], "policy", molten_preserves_core::view::FieldLabel("redaction policy"))?;
    let receipt_ref = read_ref(&fields[6], "receipt", molten_preserves_core::view::FieldLabel("redaction receipt"))?;
    require_checks(&fields[7], &CHECKS)?;
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(!reason.is_empty());
    Ok(RedactionMarker {
        marker_ref: canonical_hash(value),
        reason,
        commitment_ref,
        schema_ref,
        path_ref,
        policy_refs,
        receipt_ref,
        value: value.clone(),
    })
}
