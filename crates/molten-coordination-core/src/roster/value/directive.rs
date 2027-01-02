//! Control-registry commands and the raft command envelopes that carry them.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn control_registry_command_value(
    input: &super::types::ControlRegistryCommandInput,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    validate_control_command(input)?;
    Ok(molten_preserves_core::build::record("control-registry-command-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::CONTROL_REGISTRY_COMMAND_SCHEMA),
        molten_preserves_core::build::record("operation", vec![molten_preserves_core::build::string(&input.operation)]),
        molten_preserves_core::build::record("namespace", vec![molten_preserves_core::build::string(&input.namespace)]),
        molten_preserves_core::build::record("name", vec![molten_preserves_core::build::string(&input.name)]),
        molten_preserves_core::build::record("target", vec![molten_preserves_core::build::optional_ref_value(
            input.target_ref.as_deref(),
        )]),
        molten_preserves_core::build::checks_value(&[("control-plane-only", "pass"), ("schema-admitted", "pass")]),
    ]))
}

pub fn parse_control_registry_command(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::ControlRegistryCommand> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("control-registry-command-v1"),
        6,
        "expected <control-registry-command-v1 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::CONTROL_REGISTRY_COMMAND_SCHEMA,
        crate::roster::screening::RegistryLabel("control registry command schema"),
    )?;
    let input = super::types::ControlRegistryCommandInput {
        operation: super::columns::record_string(&fields[1], "operation")?,
        namespace: super::columns::record_string(&fields[2], "namespace")?,
        name: super::columns::record_string(&fields[3], "name")?,
        target_ref: super::columns::record_optional_ref(&fields[4], "target")?,
    };
    validate_control_command(&input)?;
    super::columns::require_check(
        &super::columns::parse_checks(&fields[5])?,
        "control-plane-only",
        crate::roster::screening::RegistryLabel("control registry command"),
    )?;
    debug_assert_eq!(fields.len(), 6);
    debug_assert!(!input.operation.is_empty());
    Ok(super::types::ControlRegistryCommand {
        command_ref: molten_preserves_core::build::canonical_hash(value),
        operation: input.operation,
        namespace: input.namespace,
        name: input.name,
        target_ref: input.target_ref,
        value: value.clone(),
    })
}

pub(crate) fn validate_control_command(input: &super::types::ControlRegistryCommandInput) -> super::denial::Result<()> {
    super::screening::validate_operation(&input.operation)?;
    super::screening::validate_namespace(&input.namespace)?;
    super::screening::validate_non_empty(
        &input.name,
        crate::roster::screening::RegistryLabel("control registry command name"),
    )?;
    super::screening::require_optional_ref(input.target_ref.as_deref(), "control registry command target ref")?;
    if is_admitted_for_namespace(input) {
        return Ok(());
    }
    Err(super::denial::RegistryError::OperationNotAdmitted {
        operation: input.operation.clone(),
        namespace: input.namespace.clone(),
    })
}

/// Each set operation writes one namespace and names a target; `remove` names none.
fn is_admitted_for_namespace(input: &super::types::ControlRegistryCommandInput) -> bool {
    let has_target = input.target_ref.is_some();
    let namespace = input.namespace.as_str();
    match input.operation.as_str() {
        "install-protocol" => namespace == "protocol" && has_target,
        "set-artifact-name" => namespace == "artifact-name" && has_target,
        "set-policy-version" => namespace == "policy" && has_target,
        "set-capability-version" => namespace == "capability" && has_target,
        "set-receipt-index" => namespace == "receipt-index" && has_target,
        "set-coordination-state" => super::screening::is_control_namespace(namespace) && has_target,
        "remove" => !has_target,
        _ => false,
    }
}

pub fn raft_command_envelope_value(
    input: &super::types::RaftCommandEnvelopeInput,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    super::screening::require_ref(&input.group_ref, crate::roster::screening::RegistryLabel("raft command group ref"))?;
    super::screening::validate_client_session(&input.client_session)?;
    super::screening::validate_refs(&input.authority_refs, "raft command authority ref")?;
    super::screening::validate_refs(&input.policy_refs, "raft command policy ref")?;
    super::screening::validate_refs(&input.resource_refs, "raft command resource ref")?;
    super::screening::validate_refs(&input.evidence_refs, "raft command evidence ref")?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: input.evidence_refs.len(),
            maximum: super::MAX_RAFT_REFS,
        },
        "raft command evidence",
    )?;
    debug_assert!(input.evidence_refs.len() <= super::MAX_RAFT_REFS);
    debug_assert!(!input.group_ref.is_empty());
    Ok(molten_preserves_core::build::record("raft-command-envelope-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_COMMAND_ENVELOPE_SCHEMA),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(&input.group_ref)]),
        molten_preserves_core::build::record("client-session", vec![molten_preserves_core::build::string(
            &input.client_session,
        )]),
        molten_preserves_core::build::record("sequence", vec![molten_preserves_core::build::u64_value(input.sequence)]),
        molten_preserves_core::build::record("command", vec![input.command.clone()]),
        molten_preserves_core::build::record("authority", vec![molten_preserves_core::build::refs_sequence(
            &input.authority_refs,
        )]),
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::refs_sequence(
            &input.policy_refs,
        )]),
        molten_preserves_core::build::record("resource", vec![molten_preserves_core::build::refs_sequence(
            &input.resource_refs,
        )]),
        molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::refs_sequence(
            &input.evidence_refs,
        )]),
        molten_preserves_core::build::checks_value(&[("schema-admitted", "pass"), ("control-plane-only", "pass")]),
    ]))
}

pub fn parse_raft_command_envelope(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::RaftCommandEnvelope> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("raft-command-envelope-v1"),
        10,
        "expected <raft-command-envelope-v1 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::RAFT_COMMAND_ENVELOPE_SCHEMA,
        crate::roster::screening::RegistryLabel("raft command envelope schema"),
    )?;
    let command = super::columns::record_value(&fields[4], "command")?;
    super::columns::require_check(
        &super::columns::parse_checks(&fields[9])?,
        "control-plane-only",
        crate::roster::screening::RegistryLabel("raft command envelope"),
    )?;
    let envelope_ref = molten_preserves_core::build::canonical_hash(value);
    debug_assert_eq!(fields.len(), 10);
    debug_assert!(!envelope_ref.is_empty());
    Ok(super::types::RaftCommandEnvelope {
        envelope_ref,
        group_ref: super::columns::record_ref(&fields[1], "group")?,
        client_session: super::columns::record_string(&fields[2], "client-session")?,
        sequence: super::columns::record_u64(&fields[3], "sequence")?,
        command,
        authority_refs: super::columns::parse_ref_sequence(&fields[5], "authority")?,
        policy_refs: super::columns::parse_ref_sequence(&fields[6], "policy")?,
        resource_refs: super::columns::parse_ref_sequence(&fields[7], "resource")?,
        evidence_refs: super::columns::parse_ref_sequence(&fields[8], "evidence")?,
        value: value.clone(),
    })
}
