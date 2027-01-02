//! Canonical delivery operation ids and the control-command delivery scope coordination requests
//! bind.
//!
//! These are the pure derivations of the delivery idempotency module: the scope profile record and
//! the operation-id record, each identified by BLAKE3 over its canonical packed bytes. The
//! Redb-backed idempotency store stays in the shell and delegates here.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod profile_tags {
    pub const SCOPE_ACTOR_TURN: &str = "actor-turn";
    pub const SCOPE_SERVICE_LIFECYCLE: &str = "service-lifecycle";
    pub const SCOPE_PROTOCOL_SESSION: &str = "protocol-session";
    pub const SCOPE_REMOTE_TOPIC: &str = "remote-dataspace-topic";
    pub const SCOPE_JOB_WORKER: &str = "job-worker";
    pub const SCOPE_CONTROL_COMMAND: &str = "control-plane-command";
}

pub use self::profile_tags::*;

const MAX_REFS: usize = 4096;
const MAX_SCOPE_NAME_LEN: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationIdInput {
    pub scope_ref: String,
    pub producer: String,
    pub consumer: String,
    pub sequence: u64,
    pub intent: String,
    pub payload_ref: String,
    pub policy_refs: Vec<String>,
}

/// A derived operation id: its canonical ref, its fields, and the canonical record it identifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedOperationId {
    pub operation_ref: String,
    pub input: OperationIdInput,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeRefInput<'a> {
    pub profile: &'a str,
    pub scope_name: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlCommandScopeInput<'a> {
    pub group_ref: &'a str,
    pub client_session: &'a str,
}

#[derive(Clone, Copy)]
struct FieldLabel<'a>(&'a str);

fn validate_scope_profile(profile: &str) -> crate::denial::Result<()> {
    match profile {
        SCOPE_ACTOR_TURN
        | SCOPE_SERVICE_LIFECYCLE
        | SCOPE_PROTOCOL_SESSION
        | SCOPE_REMOTE_TOPIC
        | SCOPE_JOB_WORKER
        | SCOPE_CONTROL_COMMAND => Ok(()),
        _ => Err(invalid!("unsupported delivery scope profile {profile}")),
    }
}

fn validate_name(value: &str, label: FieldLabel<'_>) -> crate::denial::Result<()> {
    let label = label.0;
    if value.trim().is_empty() || value.contains('\0') || value.len() > MAX_SCOPE_NAME_LEN {
        return Err(invalid!("invalid {label} {value:?}"));
    }
    Ok(())
}

fn require_ref(reference: &str, label: FieldLabel<'_>) -> crate::denial::Result<()> {
    let label = label.0;
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| {
        let prefix = molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX;
        invalid!("unsupported {label} {reference}; expected canonical content ref: {prefix}{issue}, got {reference}")
    })
}

fn validate_refs(refs: &[String], label: &str) -> crate::denial::Result<()> {
    ensure_ref_count(refs.len(), label)?;
    refs.iter().try_for_each(|reference| require_ref(reference, FieldLabel(label)))
}

/// The delivery shell's ref-list bound, with its `exceeds bound` text.
fn ensure_ref_count(count: usize, label: &str) -> crate::denial::Result<()> {
    if count > MAX_REFS {
        return Err(invalid!("{label} count {count} exceeds bound {MAX_REFS}"));
    }
    Ok(())
}

/// `<delivery-scope-profile-v1 ...>`: a named delivery scope under one scope profile.
pub fn scope_profile_value(
    scope: ScopeRefInput<'_>,
    retention_refs: &[String],
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    validate_scope_profile(scope.profile)?;
    validate_name(scope.scope_name, FieldLabel("delivery scope name"))?;
    validate_refs(retention_refs, "delivery scope retention ref")?;
    Ok(molten_preserves_core::build::record("delivery-scope-profile-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::DELIVERY_SCOPE_PROFILE_SCHEMA),
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(scope.profile)]),
        molten_preserves_core::build::record("scope-name", vec![molten_preserves_core::build::string(
            scope.scope_name,
        )]),
        molten_preserves_core::build::record("retention", vec![crate::values::strings_sequence(retention_refs)]),
        crate::values::checks_value(&[("scoped-not-global", "pass"), ("retention-policy-declared", "pass")]),
    ]))
}

pub fn scope_ref(scope: ScopeRefInput<'_>) -> crate::denial::Result<String> {
    Ok(crate::values::canonical_hash(&scope_profile_value(scope, &[])?))
}

/// The delivery scope of one client session's commands to one control-registry group.
pub fn control_command_scope_ref(input: ControlCommandScopeInput<'_>) -> crate::denial::Result<String> {
    let scope_name = format!("{}:{}", input.group_ref, input.client_session);
    scope_ref(ScopeRefInput {
        profile: SCOPE_CONTROL_COMMAND,
        scope_name: &scope_name,
    })
}

fn validate_operation_input(input: &OperationIdInput) -> crate::denial::Result<()> {
    require_ref(&input.scope_ref, FieldLabel("delivery operation scope ref"))?;
    validate_name(&input.producer, FieldLabel("delivery operation producer"))?;
    validate_name(&input.consumer, FieldLabel("delivery operation consumer"))?;
    validate_name(&input.intent, FieldLabel("delivery operation intent"))?;
    require_ref(&input.payload_ref, FieldLabel("delivery operation payload ref"))?;
    validate_refs(&input.policy_refs, "delivery operation policy ref")?;
    ensure_ref_count(input.policy_refs.len(), "delivery operation policy refs")
}

/// `<operation-id-v1 ...>`: scope, producer, consumer, scoped sequence, intent, payload, and
/// policy.
pub fn operation_id_value(
    input: &OperationIdInput,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    validate_operation_input(input)?;
    Ok(molten_preserves_core::build::record("operation-id-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::DELIVERY_OPERATION_ID_SCHEMA),
        molten_preserves_core::build::record("scope", vec![molten_preserves_core::build::string(&input.scope_ref)]),
        molten_preserves_core::build::record("producer", vec![molten_preserves_core::build::string(&input.producer)]),
        molten_preserves_core::build::record("consumer", vec![molten_preserves_core::build::string(&input.consumer)]),
        molten_preserves_core::build::record("sequence", vec![molten_preserves_core::build::u64_value(input.sequence)]),
        molten_preserves_core::build::record("intent", vec![molten_preserves_core::build::string(&input.intent)]),
        molten_preserves_core::build::record("payload", vec![molten_preserves_core::build::string(&input.payload_ref)]),
        molten_preserves_core::build::record("policy", vec![crate::values::strings_sequence(&input.policy_refs)]),
        crate::values::checks_value(&[
            ("canonical-operation-ref", "pass"),
            ("scoped-sequence", "pass"),
            ("no-wall-clock-or-path-identity", "pass"),
        ]),
    ]))
}

/// The canonical operation id of `input`.
pub fn derive_operation_id(input: OperationIdInput) -> crate::denial::Result<DerivedOperationId> {
    let value = operation_id_value(&input)?;
    Ok(DerivedOperationId {
        operation_ref: crate::values::canonical_hash(&value),
        input,
        value,
    })
}
