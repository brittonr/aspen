//! Handler bindings and effect handles, and checking a handle against a request.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::read::*;
use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn handler_binding_value(input: &HandlerBindingInput) -> Result<PackedValue> {
    validate_non_empty(&input.profile, crate::wire::FieldLabel("handler profile"))?;
    validate_non_empty(&input.adapter_kind, crate::wire::FieldLabel("handler adapter kind"))?;
    require_ref(&input.adapter_ref, crate::wire::FieldLabel("handler adapter ref"))?;
    require_optional_ref(input.executor_preflight_ref.as_deref(), "handler executor preflight ref")?;
    require_ref(&input.policy_ref, crate::wire::FieldLabel("handler policy ref"))?;
    require_ref(&input.capability_context_ref, crate::wire::FieldLabel("handler capability context ref"))?;
    require_optional_ref(input.context_ref.as_deref(), "handler authority context ref")?;
    validate_scope(&input.scope)?;
    validate_refs(&input.resource_refs, "handler resource ref")?;
    validate_operations(&input.operations)?;
    validate_refs(&input.evidence_refs, "handler evidence ref")?;
    debug_assert!(!input.profile.is_empty());
    debug_assert!(!input.operations.is_empty());
    Ok(record("handler-binding-v1", vec![
        string(EFFECT_HANDLER_BINDING_SCHEMA),
        text_field(crate::wire::RecordTag("profile"), &input.profile),
        scope_value(&input.scope),
        record("implementation", vec![
            string(&input.adapter_kind),
            string(&input.adapter_ref),
            optional_ref_value(input.executor_preflight_ref.as_deref()),
        ]),
        record("policy", vec![
            string(&input.policy_ref),
            string(&input.capability_context_ref),
            optional_ref_value(input.context_ref.as_deref()),
        ]),
        strings_field("resources", &input.resource_refs),
        strings_field("operations", &input.operations),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "deny-ambient-effects",
            "handler-binding-available",
            "policy-capability-resource-binding",
            "bluefin-non-normative-prior-art",
        ]),
    ]))
}

pub fn parse_handler_binding(value: &PackedValue) -> Result<HandlerBinding> {
    let binding = fields(value, "handler-binding-v1", 9)?;
    require_supported_schema(
        &binding[0],
        EFFECT_HANDLER_BINDING_SCHEMA,
        crate::wire::FieldLabel("handler binding schema"),
    )?;
    let implementation = fields(&binding[3], "implementation", 3)?;
    let policy = fields(&binding[4], "policy", 3)?;
    let checks = passed_checks(&binding[8])?;
    require_checks(&checks, &["deny-ambient-effects", "handler-binding-available"], "handler binding")?;
    debug_assert_eq!(binding.len(), 9);
    debug_assert_eq!(implementation.len(), 3);
    Ok(HandlerBinding {
        binding_ref: canonical_hash(value),
        profile: record_text(&binding[1], crate::wire::RecordTag("profile"), "handler binding profile")?,
        scope: parse_scope(&binding[2])?,
        adapter_kind: required_text(&implementation[0], "handler adapter kind")?,
        adapter_ref: required_ref(&implementation[1], "handler adapter ref")?,
        executor_preflight_ref: optional_ref(&implementation[2])?,
        policy_ref: required_ref(&policy[0], "handler policy ref")?,
        capability_context_ref: required_ref(&policy[1], "handler capability context ref")?,
        context_ref: optional_ref(&policy[2])?,
        resource_refs: record_refs(&binding[5], "resources")?,
        operations: record_operations(&binding[6], "operations")?,
        evidence_refs: record_refs(&binding[7], "evidence")?,
        checks,
        value: value.clone(),
    })
}

pub fn effect_handle_value(input: &EffectHandleInput) -> Result<PackedValue> {
    validate_non_empty(&input.kind, crate::wire::FieldLabel("effect handle kind"))?;
    validate_scope(&input.scope)?;
    require_ref(&input.handler_binding_ref, crate::wire::FieldLabel("effect handle handler binding ref"))?;
    validate_operations(&input.operations)?;
    require_ref(&input.capability_context_ref, crate::wire::FieldLabel("effect handle capability context ref"))?;
    require_optional_ref(input.context_ref.as_deref(), "effect handle authority context ref")?;
    validate_refs(&input.resource_refs, "effect handle resource ref")?;
    validate_handle_validity(input.not_before, input.expires_at)?;
    validate_refs(&input.revocation_refs, "effect handle revocation ref")?;
    validate_transfer(&input.transfer)?;
    require_optional_ref(input.parent_handle_ref.as_deref(), "effect handle parent ref")?;
    validate_refs(&input.evidence_refs, "effect handle evidence ref")?;
    debug_assert!(!input.kind.is_empty());
    debug_assert!(!input.operations.is_empty());
    Ok(record("effect-handle-v1", vec![
        string(EFFECT_HANDLE_SCHEMA),
        text_field(crate::wire::RecordTag("kind"), &input.kind),
        scope_value(&input.scope),
        text_field(crate::wire::RecordTag("handler"), &input.handler_binding_ref),
        strings_field("operations", &input.operations),
        record("authority", vec![
            string(&input.capability_context_ref),
            optional_ref_value(input.context_ref.as_deref()),
        ]),
        strings_field("resources", &input.resource_refs),
        record("validity", vec![
            molten_preserves_core::codec::optional_u64_value(input.not_before),
            molten_preserves_core::codec::optional_u64_value(input.expires_at),
            refs_sequence(&input.revocation_refs),
        ]),
        text_field(crate::wire::RecordTag("transfer"), &input.transfer),
        record("parent", vec![optional_ref_value(input.parent_handle_ref.as_deref())]),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "handle-not-authority",
            "handler-scoped-handle",
            "operation-set-binding",
            "scope-lifetime-binding",
        ]),
    ]))
}

pub fn parse_effect_handle(value: &PackedValue) -> Result<EffectHandle> {
    let handle = fields(value, "effect-handle-v1", 12)?;
    require_supported_schema(&handle[0], EFFECT_HANDLE_SCHEMA, crate::wire::FieldLabel("effect handle schema"))?;
    let authority = fields(&handle[5], "authority", 2)?;
    let validity = fields(&handle[7], "validity", 3)?;
    let revocation_values =
        molten_preserves_core::view::required_sequence_field(&validity[2], "effect handle revocations")?;
    let revocation_refs = revocation_values
        .iter()
        .map(|revocation| required_ref(revocation, "effect handle revocation ref"))
        .collect::<Result<Vec<_>>>()?;
    let checks = passed_checks(&handle[11])?;
    require_checks(&checks, &["handle-not-authority", "handler-scoped-handle"], "effect handle")?;
    let transfer = record_text(&handle[8], crate::wire::RecordTag("transfer"), "effect handle transfer")?;
    validate_transfer(&transfer)?;
    let not_before = optional_u64(&validity[0])?;
    let expires_at = optional_u64(&validity[1])?;
    validate_handle_validity(not_before, expires_at)?;
    debug_assert_eq!(handle.len(), 12);
    debug_assert_eq!(authority.len(), 2);
    Ok(EffectHandle {
        handle_ref: canonical_hash(value),
        kind: record_text(&handle[1], crate::wire::RecordTag("kind"), "effect handle kind")?,
        scope: parse_scope(&handle[2])?,
        handler_binding_ref: record_ref(&handle[3], crate::wire::RecordTag("handler"), "effect handle handler ref")?,
        operations: record_operations(&handle[4], "operations")?,
        capability_context_ref: required_ref(&authority[0], "effect handle capability context ref")?,
        context_ref: optional_ref(&authority[1])?,
        resource_refs: record_refs(&handle[6], "resources")?,
        not_before,
        expires_at,
        revocation_refs,
        transfer,
        parent_handle_ref: record_optional_ref(&handle[9], "parent")?,
        evidence_refs: record_refs(&handle[10], "evidence")?,
        checks,
        value: value.clone(),
    })
}

/// Parses a handler binding and a handle and checks the handle admits `request` under it.
pub fn validate_handle_for_request(
    handler_value: &PackedValue,
    handle_value: &PackedValue,
    request: &EffectHandleRequest<'_>,
) -> Result<EffectHandleValidation> {
    let handler = parse_handler_binding(handler_value)?;
    let handle = parse_effect_handle(handle_value)?;
    validate_parsed_handle_for_request(&handler, &handle, request)
}
