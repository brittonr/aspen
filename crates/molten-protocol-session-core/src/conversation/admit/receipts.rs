//! Install receipts, registries, and session states as canonical values.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type InstallReceipt = super::super::kinds::InstallReceipt;
type DialogState = super::super::kinds::DialogState;
type RegistryEntry = crate::manifest::RegistryEntry;

const PROTOCOL_INSTALL_RECEIPT_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_INSTALL_RECEIPT_SCHEMA;
const PROTOCOL_SESSION_STATE_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_SESSION_STATE_SCHEMA;

pub(crate) fn install_receipt(
    manifest: &super::super::kinds::ExchangeManifest,
    registries: &crate::manifest::SymbolRegistries,
    endpoints: Vec<super::super::kinds::RoleProjection>,
    decision: &str,
    diagnostics: Vec<String>,
) -> Result<InstallReceipt> {
    let endpoint_values: Vec<Value> = endpoints.iter().map(|endpoint| endpoint.value.clone()).collect();
    debug_assert!(matches!(decision, "pass" | "deny"));
    debug_assert_eq!(endpoint_values.len(), endpoints.len());
    let value = record("protocol-install-receipt-v1", vec![
        string(PROTOCOL_INSTALL_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("manifest", vec![manifest.value.clone()]),
        registry_value("role-registry", &registries.roles),
        registry_value("label-registry", &registries.labels),
        registry_value("payload-registry", &registries.payloads),
        record("endpoints", vec![sequence(endpoint_values)]),
        record("policy", vec![refs_sequence(&manifest.policy_refs)]),
        record("capability", vec![refs_sequence(&manifest.capability_refs)]),
        record("resource", vec![refs_sequence(&manifest.resource_refs)]),
        record("diagnostics", vec![strings_sequence(&diagnostics)]),
        checks_value(&[
            "trellis-projectability",
            "endpoint-projection",
            "install-receipt-binding",
        ]),
    ]);
    parse_install_receipt(&value)
}

/// `<label [<entry name id> ...]>` for one of the role, label, or payload registries.
pub(crate) fn registry_value(label: &str, entries: &[RegistryEntry]) -> Value {
    let values = entries
        .iter()
        .map(|entry| record("entry", vec![string(&entry.name), u64_value(u64::from(entry.id))]))
        .collect();
    record(label, vec![sequence(values)])
}

fn parse_registry(value: &Value, label: &str) -> Result<Vec<RegistryEntry>> {
    let values = field_sequence(value, label)?;
    let mut entries = Vec::with_capacity(values.len());
    for entry in values {
        let fields = simple_record(
            entry,
            molten_preserves_core::view::FieldLabel("entry"),
            2,
            "expected protocol registry entry",
        )?;
        entries.push(RegistryEntry {
            name: required_string(&fields[0], "registry entry name")?,
            id: u32::try_from(required_u64(&fields[1], "registry entry id")?)
                .map_err(|error| KernelError::artifact(format!("registry id out of range: {error}")))?,
        });
    }
    Ok(entries)
}

pub fn parse_install_receipt(value: &Value) -> Result<InstallReceipt> {
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("protocol-install-receipt-v1"),
        12,
        "expected <protocol-install-receipt-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        PROTOCOL_INSTALL_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("protocol install receipt schema"),
    )?;
    let manifest_value = record_value(&fields[2], "manifest")?;
    let endpoints = field_sequence(&fields[6], "endpoints")?
        .iter()
        .map(super::parse_role_projection)
        .collect::<Result<Vec<_>>>()?;
    let decision = record_string(&fields[1], "decision")?;
    debug_assert_eq!(fields.len(), 12);
    debug_assert!(!decision.is_empty());
    Ok(InstallReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        manifest: super::parse_exchange_manifest(&manifest_value)?,
        registries: crate::manifest::SymbolRegistries {
            roles: parse_registry(&fields[3], "role-registry")?,
            labels: parse_registry(&fields[4], "label-registry")?,
            payloads: parse_registry(&fields[5], "payload-registry")?,
        },
        endpoints,
        diagnostics: parse_string_sequence(&fields[10], "diagnostics")?,
        value: value.clone(),
    })
}

pub fn dialog_state_value(input: &super::super::kinds::DialogStateInput) -> Result<Value> {
    crate::rules::require_ref(
        &input.protocol_ref,
        molten_preserves_core::view::FieldLabel("protocol session protocol ref"),
    )?;
    crate::rules::validate_conversation_id(&input.session_id)?;
    crate::rules::validate_name(&input.role, molten_preserves_core::view::FieldLabel("protocol session role"))?;
    let endpoint = super::parse_role_projection(&input.endpoint)?;
    let _local_state = super::parse_local_state(&input.local_state)?;
    if endpoint.protocol_ref != input.protocol_ref {
        return Err(KernelError::artifact("protocol session endpoint protocol mismatch"));
    }
    crate::rules::validate_refs(&input.seen_message_refs, "protocol session seen message ref")?;
    crate::rules::validate_refs(&input.authority_refs, "protocol session authority ref")?;
    crate::rules::validate_refs(&input.resource_refs, "protocol session resource ref")?;
    if endpoint.role != input.role {
        return Err(KernelError::artifact("protocol session endpoint role mismatch"));
    }
    debug_assert_eq!(endpoint.protocol_ref, input.protocol_ref);
    debug_assert_eq!(endpoint.role, input.role);
    Ok(record("protocol-session-state-v1", vec![
        string(PROTOCOL_SESSION_STATE_SCHEMA),
        record("protocol", vec![string(&input.protocol_ref)]),
        record("session", vec![string(&input.session_id)]),
        record("role", vec![string(&input.role)]),
        record("sequence", vec![u64_value(input.sequence)]),
        record("endpoint", vec![input.endpoint.clone()]),
        record("state", vec![input.local_state.clone()]),
        record("seen", vec![refs_sequence(&input.seen_message_refs)]),
        record("authority", vec![refs_sequence(&input.authority_refs)]),
        record("resource", vec![refs_sequence(&input.resource_refs)]),
        checks_value(&[
            "canonical-session-state",
            "projected-local-state",
            "bounded-replay-window",
        ]),
    ]))
}

pub fn parse_dialog_state(value: &Value) -> Result<DialogState> {
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("protocol-session-state-v1"),
        11,
        "expected <protocol-session-state-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        PROTOCOL_SESSION_STATE_SCHEMA,
        molten_preserves_core::view::FieldLabel("protocol session state schema"),
    )?;
    let checks = parse_checks(&fields[10])?;
    require_check(&checks, "projected-local-state", molten_preserves_core::view::FieldLabel("protocol session state"))?;
    let protocol_ref = record_ref(&fields[1], "protocol")?;
    let session_id = record_string(&fields[2], "session")?;
    crate::rules::validate_conversation_id(&session_id)?;
    let role = record_string(&fields[3], "role")?;
    let sequence_value = record_u64(&fields[4], "sequence")?;
    let endpoint = super::parse_role_projection(&record_value(&fields[5], "endpoint")?)?;
    let local_state = super::parse_local_state(&record_value(&fields[6], "state")?)?;
    debug_assert_eq!(fields.len(), 11);
    debug_assert!(!session_id.is_empty());
    Ok(DialogState {
        state_ref: canonical_hash(value),
        protocol_ref,
        session_id,
        role,
        sequence: sequence_value,
        endpoint,
        local_state,
        seen_message_refs: parse_ref_sequence(&fields[7], "seen")?,
        authority_refs: parse_ref_sequence(&fields[8], "authority")?,
        resource_refs: parse_ref_sequence(&fields[9], "resource")?,
        value: value.clone(),
    })
}
