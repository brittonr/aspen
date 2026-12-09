//! Install receipts, registries, and session states as canonical values.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type ProtocolInstallReceipt = super::super::kinds::ProtocolInstallReceipt;
type ProtocolSessionState = super::super::kinds::ProtocolSessionState;
type RegistryEntry = crate::manifest::RegistryEntry;

const PROTOCOL_INSTALL_RECEIPT_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_INSTALL_RECEIPT_SCHEMA;
const PROTOCOL_SESSION_STATE_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_SESSION_STATE_SCHEMA;

pub(crate) fn install_receipt(
    manifest: &super::super::kinds::ProtocolManifest,
    registries: &crate::manifest::ProtocolRegistries,
    endpoints: Vec<super::super::kinds::ProtocolEndpoint>,
    decision: &str,
    diagnostics: Vec<String>,
) -> Result<ProtocolInstallReceipt> {
    let endpoint_values = endpoints.iter().map(|endpoint| endpoint.value.clone()).collect();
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
    parse_protocol_install_receipt(&value)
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
        let fields = simple_record(entry, "entry", 2, "expected protocol registry entry")?;
        entries.push(RegistryEntry {
            name: required_string(&fields[0], "registry entry name")?,
            id: u32::try_from(required_u64(&fields[1], "registry entry id")?)
                .map_err(|error| ProtocolError::artifact(format!("registry id out of range: {error}")))?,
        });
    }
    Ok(entries)
}

pub fn parse_protocol_install_receipt(value: &Value) -> Result<ProtocolInstallReceipt> {
    let fields = simple_record(value, "protocol-install-receipt-v1", 12, "expected <protocol-install-receipt-v1 ...>")?;
    require_schema(&fields[0], PROTOCOL_INSTALL_RECEIPT_SCHEMA, "protocol install receipt schema")?;
    let manifest_value = record_value(&fields[2], "manifest")?;
    let endpoints = field_sequence(&fields[6], "endpoints")?
        .iter()
        .map(super::parse_protocol_endpoint)
        .collect::<Result<Vec<_>>>()?;
    Ok(ProtocolInstallReceipt {
        receipt_ref: canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        manifest: super::parse_protocol_manifest(&manifest_value)?,
        registries: crate::manifest::ProtocolRegistries {
            roles: parse_registry(&fields[3], "role-registry")?,
            labels: parse_registry(&fields[4], "label-registry")?,
            payloads: parse_registry(&fields[5], "payload-registry")?,
        },
        endpoints,
        diagnostics: parse_string_sequence(&fields[10], "diagnostics")?,
        value: value.clone(),
    })
}

pub fn protocol_session_state_value(input: &super::super::kinds::ProtocolSessionStateInput) -> Result<Value> {
    crate::rules::require_ref(&input.protocol_ref, "protocol session protocol ref")?;
    crate::rules::validate_session_id(&input.session_id)?;
    crate::rules::validate_name(&input.role, "protocol session role")?;
    let endpoint = super::parse_protocol_endpoint(&input.endpoint)?;
    let _local_state = super::parse_protocol_local_state(&input.local_state)?;
    if endpoint.protocol_ref != input.protocol_ref {
        return Err(ProtocolError::artifact("protocol session endpoint protocol mismatch"));
    }
    crate::rules::validate_refs(&input.seen_message_refs, "protocol session seen message ref")?;
    crate::rules::validate_refs(&input.authority_refs, "protocol session authority ref")?;
    crate::rules::validate_refs(&input.resource_refs, "protocol session resource ref")?;
    if endpoint.role != input.role {
        return Err(ProtocolError::artifact("protocol session endpoint role mismatch"));
    }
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

pub fn parse_protocol_session_state(value: &Value) -> Result<ProtocolSessionState> {
    let fields = simple_record(value, "protocol-session-state-v1", 11, "expected <protocol-session-state-v1 ...>")?;
    require_schema(&fields[0], PROTOCOL_SESSION_STATE_SCHEMA, "protocol session state schema")?;
    let checks = parse_checks(&fields[10])?;
    require_check(&checks, "projected-local-state", "protocol session state")?;
    let protocol_ref = record_ref(&fields[1], "protocol")?;
    let session_id = record_string(&fields[2], "session")?;
    crate::rules::validate_session_id(&session_id)?;
    let role = record_string(&fields[3], "role")?;
    let sequence_value = record_u64(&fields[4], "sequence")?;
    let endpoint = super::parse_protocol_endpoint(&record_value(&fields[5], "endpoint")?)?;
    let local_state = super::parse_protocol_local_state(&record_value(&fields[6], "state")?)?;
    Ok(ProtocolSessionState {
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
