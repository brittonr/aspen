//! Encrypted references: a ciphertext bound to its commitment, encryption profile, and schema.
//! Possessing one is never authority to decrypt it.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

const CHECKS: [&str; 3] = ["ciphertext-not-authority", "commitment-bound", "schema-bound"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedRefInput {
    pub ciphertext_ref: String,
    pub commitment_ref: String,
    pub encryption_ref: String,
    pub schema_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedRef {
    pub encrypted_ref: String,
    pub ciphertext_ref: String,
    pub commitment_ref: String,
    pub encryption_ref: String,
    pub schema_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: PackedValue,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn encrypted_ref_value(input: &EncryptedRefInput) -> Result<PackedValue> {
    validate_ref(&input.ciphertext_ref, molten_preserves_core::view::FieldLabel("encrypted ref ciphertext"))?;
    validate_ref(&input.commitment_ref, molten_preserves_core::view::FieldLabel("encrypted ref commitment"))?;
    validate_ref(&input.encryption_ref, molten_preserves_core::view::FieldLabel("encrypted ref encryption profile"))?;
    validate_ref(&input.schema_ref, molten_preserves_core::view::FieldLabel("encrypted ref schema"))?;
    validate_refs(&input.policy_refs, "encrypted ref policy")?;
    validate_refs(&input.evidence_refs, "encrypted ref evidence")?;
    Ok(record("encrypted-ref-v1", vec![
        string(ENCRYPTED_REF_SCHEMA),
        record("ciphertext", vec![string(&input.ciphertext_ref)]),
        record("commitment", vec![string(&input.commitment_ref)]),
        record("encryption", vec![string(&input.encryption_ref)]),
        record("schema", vec![string(&input.schema_ref)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("evidence", vec![refs_sequence(&input.evidence_refs)]),
        checks_value(&CHECKS.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_encrypted_ref(value: &PackedValue) -> Result<EncryptedRef> {
    let fields = fields_of(value, "encrypted-ref-v1", 8)?;
    require_schema(&fields[0], ENCRYPTED_REF_SCHEMA, molten_preserves_core::view::FieldLabel("encrypted ref"))?;
    let ciphertext_ref =
        read_ref(&fields[1], "ciphertext", molten_preserves_core::view::FieldLabel("encrypted ref ciphertext"))?;
    let commitment_ref =
        read_ref(&fields[2], "commitment", molten_preserves_core::view::FieldLabel("encrypted ref commitment"))?;
    let encryption_ref =
        read_ref(&fields[3], "encryption", molten_preserves_core::view::FieldLabel("encrypted ref encryption"))?;
    let schema_ref = read_ref(&fields[4], "schema", molten_preserves_core::view::FieldLabel("encrypted ref schema"))?;
    let policy_refs = read_refs(&fields[5], "policy", molten_preserves_core::view::FieldLabel("encrypted ref policy"))?;
    let evidence_refs =
        read_refs(&fields[6], "evidence", molten_preserves_core::view::FieldLabel("encrypted ref evidence"))?;
    require_checks(&fields[7], &CHECKS)?;
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(!ciphertext_ref.is_empty());
    Ok(EncryptedRef {
        encrypted_ref: canonical_hash(value),
        ciphertext_ref,
        commitment_ref,
        encryption_ref,
        schema_ref,
        policy_refs,
        evidence_refs,
        value: value.clone(),
    })
}
