//! Secret references: the canonical, plaintext-free handle a secret is known by.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

const CHECKS: [&str; 3] = [
    "canonical-secret-ref",
    "no-plaintext-default",
    "possession-not-authority",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRefInput {
    pub secret_id: String,
    pub scope_ref: String,
    pub allowed_uses: Vec<String>,
    pub commitment_ref: String,
    pub encryption_ref: String,
    pub redaction_label_ref: String,
    pub expiry_ref: Option<String>,
    pub revocation_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRef {
    pub secret_ref: String,
    pub secret_id: String,
    pub scope_ref: String,
    pub allowed_uses: Vec<String>,
    pub commitment_ref: String,
    pub encryption_ref: String,
    pub redaction_label_ref: String,
    pub expiry_ref: Option<String>,
    pub revocation_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: PackedValue,
}

fn validate_input(input: &SecretRefInput) -> Result<()> {
    validate_non_empty(&input.secret_id, molten_preserves_core::view::FieldLabel("secret id"))?;
    validate_ref(&input.scope_ref, molten_preserves_core::view::FieldLabel("secret scope ref"))?;
    validate_allowed_uses(&input.allowed_uses)?;
    validate_ref(&input.commitment_ref, molten_preserves_core::view::FieldLabel("secret commitment ref"))?;
    validate_ref(&input.encryption_ref, molten_preserves_core::view::FieldLabel("secret encryption ref"))?;
    validate_ref(&input.redaction_label_ref, molten_preserves_core::view::FieldLabel("secret redaction label ref"))?;
    validate_optional_ref(input.expiry_ref.as_deref(), "secret expiry ref")?;
    validate_refs(&input.revocation_refs, "secret revocation ref")?;
    validate_refs(&input.evidence_refs, "secret evidence ref")
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn secret_ref_value(input: &SecretRefInput) -> Result<PackedValue> {
    validate_input(input)?;
    Ok(record("secret-ref-v1", vec![
        string(SECRET_REF_SCHEMA),
        record("secret-id", vec![string(&input.secret_id)]),
        record("scope", vec![string(&input.scope_ref)]),
        record("allowed-use", vec![refs_sequence(&input.allowed_uses)]),
        record("commitment", vec![string(&input.commitment_ref)]),
        record("encryption", vec![string(&input.encryption_ref)]),
        record("redaction-label", vec![string(&input.redaction_label_ref)]),
        record("expiry", vec![optional_ref_value(input.expiry_ref.as_deref())]),
        record("revocation", vec![refs_sequence(&input.revocation_refs)]),
        record("evidence", vec![refs_sequence(&input.evidence_refs)]),
        checks_value(&CHECKS.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_secret_ref(value: &PackedValue) -> Result<SecretRef> {
    let fields = fields_of(value, "secret-ref-v1", 11)?;
    require_schema(&fields[0], SECRET_REF_SCHEMA, molten_preserves_core::view::FieldLabel("secret ref"))?;
    let secret_id = read_string(&fields[1], "secret-id", molten_preserves_core::view::FieldLabel("secret id"))?;
    let scope_ref = read_ref(&fields[2], "scope", molten_preserves_core::view::FieldLabel("secret scope ref"))?;
    let allowed_uses =
        read_strings(&fields[3], "allowed-use", molten_preserves_core::view::FieldLabel("secret allowed uses"))?;
    validate_allowed_uses(&allowed_uses)?;
    let commitment_ref =
        read_ref(&fields[4], "commitment", molten_preserves_core::view::FieldLabel("secret commitment ref"))?;
    let encryption_ref =
        read_ref(&fields[5], "encryption", molten_preserves_core::view::FieldLabel("secret encryption ref"))?;
    let redaction_label_ref =
        read_ref(&fields[6], "redaction-label", molten_preserves_core::view::FieldLabel("secret redaction label ref"))?;
    let expiry_ref =
        read_optional_ref(&fields[7], "expiry", molten_preserves_core::view::FieldLabel("secret expiry ref"))?;
    let revocation_refs =
        read_refs(&fields[8], "revocation", molten_preserves_core::view::FieldLabel("secret revocation refs"))?;
    let evidence_refs =
        read_refs(&fields[9], "evidence", molten_preserves_core::view::FieldLabel("secret evidence refs"))?;
    require_checks(&fields[10], &CHECKS)?;
    debug_assert_eq!(fields.len(), 11);
    debug_assert!(!allowed_uses.is_empty());
    Ok(SecretRef {
        secret_ref: canonical_hash(value),
        secret_id,
        scope_ref,
        allowed_uses,
        commitment_ref,
        encryption_ref,
        redaction_label_ref,
        expiry_ref,
        revocation_refs,
        evidence_refs,
        value: value.clone(),
    })
}
