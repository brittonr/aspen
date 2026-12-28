//! Canonical authority identity, context, revocation, capability, and receipt records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod read;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;
pub use read::bound_authority_ref;
use read::*;

use super::*;
use crate::denial::*;
use crate::wire::*;

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn identity_value(input: IdentityValueInput<'_>) -> Result<PackedValue> {
    validate_identity_type(input.identity_type)?;
    validate_non_empty(input.id, "authority identity id")?;
    validate_non_empty(input.display_name, "authority identity display name")?;
    validate_refs(input.key_refs, "authority identity key ref")?;
    validate_refs(input.parent_refs, "authority identity parent ref")?;
    validate_refs(input.metadata_refs, "authority identity metadata ref")?;
    Ok(record("authority-identity-v1", vec![
        string(AUTHORITY_IDENTITY_SCHEMA),
        record("identity", vec![
            text_field("type", input.identity_type),
            text_field("id", input.id),
            text_field("display-name", input.display_name),
        ]),
        strings_field("keys", input.key_refs),
        strings_field("parents", input.parent_refs),
        strings_field("metadata", input.metadata_refs),
        passing_checks(&["names-are-metadata", "identity-alone-grants-no-authority"]),
    ]))
}

pub fn parse_identity(value: &PackedValue) -> Result<Identity> {
    let fields = fields_or(value, "authority-identity-v1", 6, "expected <authority-identity-v1 ...>")?;
    require_schema(&fields[0], AUTHORITY_IDENTITY_SCHEMA, "authority identity schema")?;
    let identity = fields_or(&fields[1], "identity", 3, "authority identity missing identity field")?;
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
    require_ref(input.subject_ref, "authority context subject ref")?;
    input.capabilities.iter().try_for_each(validate_capability)?;
    validate_refs(input.delegation_refs, "authority context delegation ref")?;
    validate_refs(input.revocation_refs, "authority context revocation ref")?;
    validate_refs(input.key_refs, "authority context key ref")?;
    validate_refs(input.policy_refs, "authority context policy ref")?;
    validate_refs(input.evidence_refs, "authority context evidence ref")?;
    let capabilities = input.capabilities.iter().map(capability_value).collect();
    Ok(record("authority-context-v1", vec![
        string(AUTHORITY_CONTEXT_SCHEMA),
        text_field("subject", input.subject_ref),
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
    let fields = fields_or(value, "authority-context-v1", 10, "expected <authority-context-v1 ...>")?;
    require_schema(&fields[0], AUTHORITY_CONTEXT_SCHEMA, "authority context schema")?;
    let validity = fields_or(&fields[4], "validity", 2, "authority context missing validity")?;
    require_check(&checks(&fields[9])?, "revocation-checked-at-admission")?;
    Ok(Context {
        context_ref: canonical_hash(value),
        subject_ref: record_string(&fields[1], "subject")?,
        capabilities: capability_sequence(&fields[2])?,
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
    require_ref(input.target_ref, "authority revocation target ref")?;
    validate_non_empty(input.reason, "authority revocation reason")?;
    require_ref(input.issuer_ref, "authority revocation issuer ref")?;
    validate_refs(input.evidence_refs, "authority revocation evidence ref")?;
    Ok(record("authority-revocation-v1", vec![
        string(AUTHORITY_REVOCATION_SCHEMA),
        record("target", vec![
            text_field("kind", input.target_kind),
            text_field("ref", input.target_ref),
        ]),
        text_field("reason", input.reason),
        record("effective-at", vec![u64_value(input.effective_at)]),
        text_field("issuer", input.issuer_ref),
        strings_field("evidence", input.evidence_refs),
        passing_checks(&["revocation-target-bound", "authority-cleanup-required"]),
    ]))
}

pub fn parse_revocation(value: &PackedValue) -> Result<Revocation> {
    let fields = fields_or(value, "authority-revocation-v1", 7, "expected <authority-revocation-v1 ...>")?;
    require_schema(&fields[0], AUTHORITY_REVOCATION_SCHEMA, "authority revocation schema")?;
    let target = fields_or(&fields[1], "target", 2, "authority revocation missing target")?;
    require_check(&checks(&fields[6])?, "authority-cleanup-required")?;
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
        text_field("operation", input.operation),
        text_field("decision", input.decision),
        record("authority-context", vec![optional_ref_value(input.context_ref)]),
        record("request", vec![
            text_field("capability", input.capability),
            text_field("scope", input.scope),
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

pub fn capability_value(capability: &Capability) -> PackedValue {
    record("capability", vec![
        text_field("name", &capability.capability),
        text_field("scope", &capability.scope),
        text_field("attenuation", &capability.attenuation),
    ])
}

/// The canonical reference a revocation names to revoke one capability of `subject_ref`.
pub fn capability_ref(subject_ref: &str, capability: &Capability) -> String {
    canonical_hash(&record("authority-capability-ref", vec![string(subject_ref), capability_value(capability)]))
}

fn parse_capability(value: &PackedValue) -> Result<Capability> {
    let fields = fields_or(value, "capability", 3, "expected authority capability")?;
    let capability = Capability {
        capability: record_string(&fields[0], "name")?,
        scope: record_string(&fields[1], "scope")?,
        attenuation: record_string(&fields[2], "attenuation")?,
    };
    validate_capability(&capability)?;
    Ok(capability)
}

fn capability_sequence(value: &PackedValue) -> Result<Vec<Capability>> {
    field_sequence(value, "capabilities")?.iter().map(parse_capability).collect()
}
