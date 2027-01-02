//! Canonical authority identity, context, revocation, capability, and receipt records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod read;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;
pub use read::bound_principal_ref;
use read::*;

use super::*;
use crate::denial::*;
use crate::wire::*;

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn identity_value(input: IdentityValueInput<'_>) -> Result<PackedValue> {
    validate_identity_type(input.identity_type)?;
    validate_non_empty(input.id, crate::wire::FieldLabel("authority identity id"))?;
    validate_non_empty(input.display_name, crate::wire::FieldLabel("authority identity display name"))?;
    validate_refs(input.key_refs, "authority identity key ref")?;
    validate_refs(input.parent_refs, "authority identity parent ref")?;
    validate_refs(input.metadata_refs, "authority identity metadata ref")?;
    debug_assert!(!input.id.is_empty());
    debug_assert!(!input.display_name.is_empty());
    Ok(record("authority-identity-v1", vec![
        string(AUTHORITY_IDENTITY_SCHEMA),
        record("identity", vec![
            text_field(crate::wire::RecordTag("type"), input.identity_type),
            text_field(crate::wire::RecordTag("id"), input.id),
            text_field(crate::wire::RecordTag("display-name"), input.display_name),
        ]),
        strings_field("keys", input.key_refs),
        strings_field("parents", input.parent_refs),
        strings_field("metadata", input.metadata_refs),
        passing_checks(&["names-are-metadata", "identity-alone-grants-no-authority"]),
    ]))
}

pub fn parse_identity(value: &PackedValue) -> Result<Identity> {
    let fields =
        fields_or(value, crate::wire::RecordTag("authority-identity-v1"), 6, "expected <authority-identity-v1 ...>")?;
    require_schema(&fields[0], AUTHORITY_IDENTITY_SCHEMA, crate::wire::FieldLabel("authority identity schema"))?;
    let identity =
        fields_or(&fields[1], crate::wire::RecordTag("identity"), 3, "authority identity missing identity field")?;
    require_check(&checks(&fields[5])?, "identity-alone-grants-no-authority")?;
    Ok(Identity {
        identity_ref: canonical_hash(value),
        identity_type: record_string(&identity[0], "type")?,
        id: record_string(&identity[1], "id")?,
        display_name: record_string(&identity[2], "display-name")?,
        key_refs: ref_sequence(&fields[2], "keys")?,
        parent_refs: ref_sequence(&fields[3], "parents")?,
        metadata_refs: ref_sequence(&fields[4], "metadata")?,
        value: value.clone(),
    })
}

pub fn context_value(input: ContextValueInput<'_>) -> Result<PackedValue> {
    require_ref(input.subject_ref, crate::wire::FieldLabel("authority context subject ref"))?;
    input.capabilities.iter().try_for_each(validate_grant)?;
    validate_refs(input.delegation_refs, "authority context delegation ref")?;
    validate_refs(input.revocation_refs, "authority context revocation ref")?;
    validate_refs(input.key_refs, "authority context key ref")?;
    validate_refs(input.policy_refs, "authority context policy ref")?;
    validate_refs(input.evidence_refs, "authority context evidence ref")?;
    let capabilities: Vec<_> = input.capabilities.iter().map(grant_value).collect();
    debug_assert!(!input.subject_ref.is_empty());
    debug_assert_eq!(capabilities.len(), input.capabilities.len());
    Ok(record("authority-context-v1", vec![
        string(AUTHORITY_CONTEXT_SCHEMA),
        text_field(crate::wire::RecordTag("subject"), input.subject_ref),
        record("capabilities", vec![sequence(capabilities)]),
        strings_field("delegations", input.delegation_refs),
        record("validity", vec![
            molten_preserves_core::codec::optional_u64_value(input.not_before),
            molten_preserves_core::codec::optional_u64_value(input.expires_at),
        ]),
        strings_field("revocations", input.revocation_refs),
        strings_field("keys", input.key_refs),
        strings_field("policy", input.policy_refs),
        strings_field("evidence", input.evidence_refs),
        passing_checks(&[
            "scoped-capabilities",
            "attenuation-monotonic",
            "revocation-checked-at-admission",
        ]),
    ]))
}

pub fn parse_context(value: &PackedValue) -> Result<Context> {
    let fields =
        fields_or(value, crate::wire::RecordTag("authority-context-v1"), 10, "expected <authority-context-v1 ...>")?;
    require_schema(&fields[0], AUTHORITY_CONTEXT_SCHEMA, crate::wire::FieldLabel("authority context schema"))?;
    let validity = fields_or(&fields[4], crate::wire::RecordTag("validity"), 2, "authority context missing validity")?;
    require_check(&checks(&fields[9])?, "revocation-checked-at-admission")?;
    debug_assert_eq!(fields.len(), 10);
    debug_assert_eq!(validity.len(), 2);
    Ok(Context {
        context_ref: canonical_hash(value),
        subject_ref: record_string(&fields[1], "subject")?,
        capabilities: grant_sequence(&fields[2])?,
        delegation_refs: ref_sequence(&fields[3], "delegations")?,
        not_before: optional_u64(&validity[0])?,
        expires_at: optional_u64(&validity[1])?,
        revocation_refs: ref_sequence(&fields[5], "revocations")?,
        key_refs: ref_sequence(&fields[6], "keys")?,
        policy_refs: ref_sequence(&fields[7], "policy")?,
        evidence_refs: ref_sequence(&fields[8], "evidence")?,
        value: value.clone(),
    })
}

pub fn revocation_value(input: RevocationValueInput<'_>) -> Result<PackedValue> {
    validate_revocation_target(input.target_kind)?;
    require_ref(input.target_ref, crate::wire::FieldLabel("authority revocation target ref"))?;
    validate_non_empty(input.reason, crate::wire::FieldLabel("authority revocation reason"))?;
    require_ref(input.issuer_ref, crate::wire::FieldLabel("authority revocation issuer ref"))?;
    validate_refs(input.evidence_refs, "authority revocation evidence ref")?;
    Ok(record("authority-revocation-v1", vec![
        string(AUTHORITY_REVOCATION_SCHEMA),
        record("target", vec![
            text_field(crate::wire::RecordTag("kind"), input.target_kind),
            text_field(crate::wire::RecordTag("ref"), input.target_ref),
        ]),
        text_field(crate::wire::RecordTag("reason"), input.reason),
        record("effective-at", vec![u64_value(input.effective_at)]),
        text_field(crate::wire::RecordTag("issuer"), input.issuer_ref),
        strings_field("evidence", input.evidence_refs),
        passing_checks(&["revocation-target-bound", "authority-cleanup-required"]),
    ]))
}

pub fn parse_revocation(value: &PackedValue) -> Result<Revocation> {
    let fields = fields_or(
        value,
        crate::wire::RecordTag("authority-revocation-v1"),
        7,
        "expected <authority-revocation-v1 ...>",
    )?;
    require_schema(&fields[0], AUTHORITY_REVOCATION_SCHEMA, crate::wire::FieldLabel("authority revocation schema"))?;
    let target = fields_or(&fields[1], crate::wire::RecordTag("target"), 2, "authority revocation missing target")?;
    require_check(&checks(&fields[6])?, "authority-cleanup-required")?;
    debug_assert_eq!(fields.len(), 7);
    debug_assert_eq!(target.len(), 2);
    Ok(Revocation {
        revocation_ref: canonical_hash(value),
        target_kind: record_string(&target[0], "kind")?,
        target_ref: record_string(&target[1], "ref")?,
        reason: record_string(&fields[2], "reason")?,
        effective_at: record_u64(&fields[3], "effective-at")?,
        issuer_ref: record_string(&fields[4], "issuer")?,
        evidence_refs: ref_sequence(&fields[5], "evidence")?,
        value: value.clone(),
    })
}

pub fn parse_revocations(values: &[PackedValue]) -> Result<Vec<Revocation>> {
    values.iter().map(parse_revocation).collect()
}

pub fn receipt_value(input: ReceiptValueInput<'_>) -> PackedValue {
    record("authority-receipt-v1", vec![
        string(AUTHORITY_RECEIPT_SCHEMA),
        text_field(crate::wire::RecordTag("operation"), input.operation),
        text_field(crate::wire::RecordTag("decision"), input.decision),
        record("authority-context", vec![optional_ref_value(input.context_ref)]),
        record("request", vec![
            text_field(crate::wire::RecordTag("capability"), input.capability),
            text_field(crate::wire::RecordTag("scope"), input.scope),
            record("logical-time", vec![u64_value(input.logical_time)]),
        ]),
        record("diagnostics", vec![refs_sequence(input.diagnostics)]),
        passing_checks(&[
            "authority-context-recorded",
            "revocation-checked",
            "expiry-checked",
            "replay-does-not-mint-authority",
        ]),
    ])
}

pub fn grant_value(capability: &Grant) -> PackedValue {
    record("capability", vec![
        text_field(crate::wire::RecordTag("name"), &capability.capability),
        text_field(crate::wire::RecordTag("scope"), &capability.scope),
        text_field(crate::wire::RecordTag("attenuation"), &capability.attenuation),
    ])
}

/// The canonical reference a revocation names to revoke one capability of `subject_ref`.
pub fn grant_ref(subject_ref: &str, capability: &Grant) -> String {
    canonical_hash(&record("authority-capability-ref", vec![string(subject_ref), grant_value(capability)]))
}

fn parse_grant(value: &PackedValue) -> Result<Grant> {
    let fields = fields_or(value, crate::wire::RecordTag("capability"), 3, "expected authority capability")?;
    let capability = Grant {
        capability: record_string(&fields[0], "name")?,
        scope: record_string(&fields[1], "scope")?,
        attenuation: record_string(&fields[2], "attenuation")?,
    };
    validate_grant(&capability)?;
    Ok(capability)
}

fn grant_sequence(value: &PackedValue) -> Result<Vec<Grant>> {
    field_sequence(value, "capabilities")?.iter().map(parse_grant).collect()
}
