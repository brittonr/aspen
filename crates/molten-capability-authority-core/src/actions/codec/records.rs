//! Effect manifests, handler profiles, effect requests and responses, and binding receipts.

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
pub fn effect_manifest_value(input: &EffectManifestInput) -> Result<PackedValue> {
    validate_non_empty(&input.artifact_kind, crate::wire::FieldLabel("effect manifest artifact kind"))?;
    require_ref(&input.artifact_ref, crate::wire::FieldLabel("effect manifest artifact ref"))?;
    validate_executor_kind(&input.executor_kind)?;
    validate_declared_effects(&input.declared_effects)?;
    validate_refs(&input.policy_refs, "effect manifest policy ref")?;
    validate_refs(&input.evidence_refs, "effect manifest evidence ref")?;
    let effects = input.declared_effects.iter().map(declared_effect_value).collect();
    debug_assert!(!input.artifact_kind.is_empty());
    debug_assert!(!input.executor_kind.is_empty());
    Ok(record("effect-manifest-v1", vec![
        string(EFFECT_MANIFEST_SCHEMA),
        record("artifact", vec![string(&input.artifact_kind), string(&input.artifact_ref)]),
        text_field(crate::wire::RecordTag("executor"), &input.executor_kind),
        record("effects", vec![sequence(effects)]),
        strings_field("policy", &input.policy_refs),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "declared-effect-ids",
            "artifact-effect-manifest-link",
            "no-unison-runtime-compatibility",
            "deny-undeclared-effects",
        ]),
    ]))
}

pub fn parse_effect_manifest(value: &PackedValue) -> Result<EffectManifest> {
    let fields = fields(value, "effect-manifest-v1", 7)?;
    require_supported_schema(&fields[0], EFFECT_MANIFEST_SCHEMA, crate::wire::FieldLabel("effect manifest schema"))?;
    let artifact = super::read::fields(&fields[1], "artifact", 2)?;
    let executor = super::read::fields(&fields[2], "executor", 1)?;
    let artifact_kind = required_text(&artifact[0], "effect manifest artifact kind")?;
    let artifact_ref = required_ref(&artifact[1], "effect manifest artifact ref")?;
    let executor_kind = required_text(&executor[0], "effect manifest executor kind")?;
    validate_executor_kind(&executor_kind)?;
    let declared_effects = declared_effects(&fields[3])?;
    let policy_refs = record_refs(&fields[4], "policy")?;
    let evidence_refs = record_refs(&fields[5], "evidence")?;
    let checks = passed_checks(&fields[6])?;
    require_checks(&checks, &["declared-effect-ids", "artifact-effect-manifest-link"], "effect manifest")?;
    debug_assert_eq!(fields.len(), 7);
    debug_assert!(!artifact_kind.is_empty());
    Ok(EffectManifest {
        manifest_ref: canonical_hash(value),
        artifact_kind,
        artifact_ref,
        executor_kind,
        declared_effects,
        policy_refs,
        evidence_refs,
        checks,
        value: value.clone(),
    })
}

pub fn handler_profile_value(input: &HandlerProfileInput) -> Result<PackedValue> {
    validate_handler_profile(&input.profile)?;
    validate_refs(&input.handler_binding_refs, "handler profile binding ref")?;
    validate_unique_refs(&input.handler_binding_refs, "handler profile binding ref")?;
    require_ref(&input.policy_ref, crate::wire::FieldLabel("handler profile policy ref"))?;
    require_ref(&input.capability_context_ref, crate::wire::FieldLabel("handler profile capability context ref"))?;
    validate_refs(&input.resource_refs, "handler profile resource ref")?;
    validate_refs(&input.evidence_refs, "handler profile evidence ref")?;
    debug_assert!(!input.profile.is_empty());
    debug_assert!(!input.policy_ref.is_empty());
    Ok(record("handler-profile-v1", vec![
        string(EFFECT_HANDLER_PROFILE_SCHEMA),
        text_field(crate::wire::RecordTag("profile"), &input.profile),
        strings_field("handler-bindings", &input.handler_binding_refs),
        record("policy", vec![string(&input.policy_ref), string(&input.capability_context_ref)]),
        strings_field("resources", &input.resource_refs),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "handler-profile-admitted",
            "policy-capability-resource-binding",
            "deny-ambient-effects",
        ]),
    ]))
}

pub fn parse_handler_profile(value: &PackedValue) -> Result<HandlerProfile> {
    let fields = fields(value, "handler-profile-v1", 7)?;
    require_supported_schema(
        &fields[0],
        EFFECT_HANDLER_PROFILE_SCHEMA,
        crate::wire::FieldLabel("handler profile schema"),
    )?;
    let profile = record_text(&fields[1], crate::wire::RecordTag("profile"), "handler profile")?;
    validate_handler_profile(&profile)?;
    let policy = super::read::fields(&fields[3], "policy", 2)?;
    let checks = passed_checks(&fields[6])?;
    require_checks(&checks, &["handler-profile-admitted"], "handler profile")?;
    debug_assert_eq!(fields.len(), 7);
    debug_assert_eq!(policy.len(), 2);
    Ok(HandlerProfile {
        profile_ref: canonical_hash(value),
        profile,
        handler_binding_refs: record_refs(&fields[2], "handler-bindings")?,
        policy_ref: required_ref(&policy[0], "handler profile policy ref")?,
        capability_context_ref: required_ref(&policy[1], "handler profile capability context ref")?,
        resource_refs: record_refs(&fields[4], "resources")?,
        evidence_refs: record_refs(&fields[5], "evidence")?,
        checks,
        value: value.clone(),
    })
}

pub fn effect_request_value(input: &EffectRequestInput) -> Result<PackedValue> {
    require_ref(&input.artifact_ref, crate::wire::FieldLabel("effect request artifact ref"))?;
    validate_effect_id(&input.effect_id)?;
    validate_operation(&input.operation)?;
    validate_handler_profile(&input.handler_profile)?;
    require_ref(&input.input_ref, crate::wire::FieldLabel("effect request input ref"))?;
    validate_refs(&input.capability_refs, "effect request capability ref")?;
    validate_refs(&input.evidence_refs, "effect request evidence ref")?;
    debug_assert!(!input.effect_id.is_empty());
    debug_assert!(!input.operation.is_empty());
    Ok(record("effect-request-v1", vec![
        string(EFFECT_REQUEST_SCHEMA),
        text_field(crate::wire::RecordTag("artifact"), &input.artifact_ref),
        record("effect", vec![string(&input.effect_id), string(&input.operation)]),
        text_field(crate::wire::RecordTag("handler-profile"), &input.handler_profile),
        text_field(crate::wire::RecordTag("input"), &input.input_ref),
        strings_field("capabilities", &input.capability_refs),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "canonical-effect-request",
            "manifest-effect-id-bound",
            "handler-profile-bound",
        ]),
    ]))
}

pub fn parse_effect_request(value: &PackedValue) -> Result<EffectRequest> {
    let fields = fields(value, "effect-request-v1", 8)?;
    require_supported_schema(&fields[0], EFFECT_REQUEST_SCHEMA, crate::wire::FieldLabel("effect request schema"))?;
    let effect = super::read::fields(&fields[2], "effect", 2)?;
    let effect_id = required_text(&effect[0], "effect request effect id")?;
    let operation = required_text(&effect[1], "effect request operation")?;
    validate_effect_id(&effect_id)?;
    validate_operation(&operation)?;
    let handler_profile =
        record_text(&fields[3], crate::wire::RecordTag("handler-profile"), "effect request handler profile")?;
    validate_handler_profile(&handler_profile)?;
    let checks = passed_checks(&fields[7])?;
    require_checks(&checks, &["canonical-effect-request"], "effect request")?;
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(!effect_id.is_empty());
    Ok(EffectRequest {
        request_ref: canonical_hash(value),
        artifact_ref: record_ref(&fields[1], crate::wire::RecordTag("artifact"), "effect request artifact ref")?,
        effect_id,
        operation,
        handler_profile,
        input_ref: record_ref(&fields[4], crate::wire::RecordTag("input"), "effect request input ref")?,
        capability_refs: record_refs(&fields[5], "capabilities")?,
        evidence_refs: record_refs(&fields[6], "evidence")?,
        checks,
        value: value.clone(),
    })
}

pub fn effect_response_value(input: &EffectResponseInput) -> Result<PackedValue> {
    validate_decision(&input.decision)?;
    require_ref(&input.request_ref, crate::wire::FieldLabel("effect response request ref"))?;
    require_optional_ref(input.output_ref.as_deref(), "effect response output ref")?;
    validate_refs(&input.evidence_refs, "effect response evidence ref")?;
    Ok(record("effect-response-v1", vec![
        string(EFFECT_RESPONSE_SCHEMA),
        text_field(crate::wire::RecordTag("request"), &input.request_ref),
        text_field(crate::wire::RecordTag("decision"), &input.decision),
        record("output", vec![optional_ref_value(input.output_ref.as_deref())]),
        strings_field("diagnostics", &input.diagnostics),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&["canonical-effect-response", "request-ref-bound", "decision-recorded"]),
    ]))
}

pub fn parse_effect_response(value: &PackedValue) -> Result<EffectResponse> {
    let fields = fields(value, "effect-response-v1", 7)?;
    require_supported_schema(&fields[0], EFFECT_RESPONSE_SCHEMA, crate::wire::FieldLabel("effect response schema"))?;
    let decision = record_text(&fields[2], crate::wire::RecordTag("decision"), "effect response decision")?;
    validate_decision(&decision)?;
    let checks = passed_checks(&fields[6])?;
    require_checks(&checks, &["canonical-effect-response"], "effect response")?;
    Ok(EffectResponse {
        response_ref: canonical_hash(value),
        request_ref: record_ref(&fields[1], crate::wire::RecordTag("request"), "effect response request ref")?,
        decision,
        output_ref: record_optional_ref(&fields[3], "output")?,
        diagnostics: record_texts(&fields[4], "diagnostics")?,
        evidence_refs: record_refs(&fields[5], "evidence")?,
        checks,
        value: value.clone(),
    })
}
