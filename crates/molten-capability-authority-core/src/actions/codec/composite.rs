//! Compound handler profiles, dynamic operation records, attenuated handles, and handle cleanup
//! receipts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::read::*;
use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const EMPTY_COMPOUND: &str = "compound handler profile must expose at least one child handle";

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn compound_handler_profile_value(input: &CompoundHandlerProfileInput) -> Result<PackedValue> {
    validate_non_empty(&input.profile, "compound handler profile")?;
    validate_scope(&input.scope)?;
    validate_refs(&input.handler_binding_refs, "compound handler binding ref")?;
    validate_refs(&input.child_handle_refs, "compound child handle ref")?;
    validate_unique_refs(&input.handler_binding_refs, "compound handler binding ref")?;
    validate_unique_refs(&input.child_handle_refs, "compound child handle ref")?;
    if input.child_handle_refs.is_empty() {
        return Err(KernelError::Denied(EMPTY_COMPOUND));
    }
    require_ref(&input.policy_ref, "compound handler policy ref")?;
    require_ref(&input.capability_context_ref, "compound handler capability context ref")?;
    require_optional_ref(input.context_ref.as_deref(), "compound handler authority context ref")?;
    validate_refs(&input.resource_refs, "compound handler resource ref")?;
    validate_refs(&input.evidence_refs, "compound handler evidence ref")?;
    Ok(record("compound-handler-profile-v1", vec![
        string(EFFECT_COMPOUND_HANDLER_SCHEMA),
        text_field("profile", &input.profile),
        scope_value(&input.scope),
        strings_field("handler-bindings", &input.handler_binding_refs),
        strings_field("child-handles", &input.child_handle_refs),
        record("policy", vec![
            string(&input.policy_ref),
            string(&input.capability_context_ref),
            optional_ref_value(input.context_ref.as_deref()),
        ]),
        strings_field("resources", &input.resource_refs),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "compound-handler-profile",
            "child-handle-ref-binding",
            "shared-policy-capability-resource",
            "no-ambient-effects",
        ]),
    ]))
}

pub fn parse_compound_handler_profile(value: &PackedValue) -> Result<CompoundHandlerProfile> {
    let profile = fields(value, "compound-handler-profile-v1", 9)?;
    require_supported_schema(&profile[0], EFFECT_COMPOUND_HANDLER_SCHEMA, "compound handler schema")?;
    let policy = fields(&profile[5], "policy", 3)?;
    let handler_binding_refs = record_refs(&profile[3], "handler-bindings")?;
    let child_handle_refs = record_refs(&profile[4], "child-handles")?;
    validate_unique_refs(&handler_binding_refs, "compound handler binding ref")?;
    validate_unique_refs(&child_handle_refs, "compound child handle ref")?;
    if child_handle_refs.is_empty() {
        return Err(KernelError::Denied(EMPTY_COMPOUND));
    }
    let checks = passed_checks(&profile[8])?;
    require_checks(&checks, &["compound-handler-profile", "child-handle-ref-binding"], "compound handler profile")?;
    Ok(CompoundHandlerProfile {
        profile_ref: canonical_hash(value),
        profile: record_text(&profile[1], "profile", "compound handler profile")?,
        scope: parse_scope(&profile[2])?,
        handler_binding_refs,
        child_handle_refs,
        policy_ref: required_ref(&policy[0], "compound handler policy ref")?,
        capability_context_ref: required_ref(&policy[1], "compound handler capability context ref")?,
        context_ref: optional_ref(&policy[2])?,
        resource_refs: record_refs(&profile[6], "resources")?,
        evidence_refs: record_refs(&profile[7], "evidence")?,
        checks,
        value: value.clone(),
    })
}

pub fn dynamic_operation_record_value(input: &DynamicOperationRecordInput) -> Result<PackedValue> {
    validate_operation(&input.operation)?;
    require_ref(&input.adapter_ref, "dynamic operation adapter ref")?;
    require_ref(&input.callable_ref, "dynamic operation callable ref")?;
    require_ref(&input.request_ref, "dynamic operation request ref")?;
    require_ref(&input.response_ref, "dynamic operation response ref")?;
    require_ref(&input.policy_ref, "dynamic operation policy ref")?;
    require_ref(&input.capability_context_ref, "dynamic operation capability context ref")?;
    validate_refs(&input.resource_refs, "dynamic operation resource ref")?;
    validate_refs(&input.evidence_refs, "dynamic operation evidence ref")?;
    Ok(record("dynamic-operation-v1", vec![
        string(EFFECT_DYNAMIC_OPERATION_SCHEMA),
        text_field("operation", &input.operation),
        text_field("adapter", &input.adapter_ref),
        text_field("callable", &input.callable_ref),
        text_field("request", &input.request_ref),
        text_field("response", &input.response_ref),
        record("policy", vec![string(&input.policy_ref), string(&input.capability_context_ref)]),
        strings_field("resources", &input.resource_refs),
        strings_field("evidence", &input.evidence_refs),
        passing_checks(&[
            "reviewed-dynamic-operation",
            "canonical-request-response",
            "policy-capability-resource-binding",
        ]),
    ]))
}

pub fn parse_dynamic_operation_record(value: &PackedValue) -> Result<DynamicOperationRecord> {
    let operation = fields(value, "dynamic-operation-v1", 10)?;
    require_supported_schema(&operation[0], EFFECT_DYNAMIC_OPERATION_SCHEMA, "dynamic operation schema")?;
    let policy = fields(&operation[6], "policy", 2)?;
    let checks = passed_checks(&operation[9])?;
    require_checks(&checks, &["reviewed-dynamic-operation", "canonical-request-response"], "dynamic operation")?;
    Ok(DynamicOperationRecord {
        record_ref: canonical_hash(value),
        operation: record_text(&operation[1], "operation", "dynamic operation name")?,
        adapter_ref: record_ref(&operation[2], "adapter", "dynamic operation adapter ref")?,
        callable_ref: record_ref(&operation[3], "callable", "dynamic operation callable ref")?,
        request_ref: record_ref(&operation[4], "request", "dynamic operation request ref")?,
        response_ref: record_ref(&operation[5], "response", "dynamic operation response ref")?,
        policy_ref: required_ref(&policy[0], "dynamic operation policy ref")?,
        capability_context_ref: required_ref(&policy[1], "dynamic operation capability context ref")?,
        resource_refs: record_refs(&operation[7], "resources")?,
        evidence_refs: record_refs(&operation[8], "evidence")?,
        checks,
        value: value.clone(),
    })
}

/// A child handle of `parent_handle_value` narrowed to `input`'s scope, operations, transfer, and
/// expiry; it keeps the parent's authority and records the parent's ref.
pub fn attenuated_handle_value(
    parent_handle_value: &PackedValue,
    input: &HandleAttenuationInput,
) -> Result<PackedValue> {
    let parent = parse_effect_handle(parent_handle_value)?;
    validate_scope_narrows(&parent.scope, &input.scope)?;
    validate_operation_subset(&parent.operations, &input.operations)?;
    validate_transfer_attenuation(&parent.transfer, &input.transfer)?;
    validate_expiry_attenuation(parent.expires_at, input.expires_at)?;
    validate_refs(&input.evidence_refs, "attenuated handle evidence ref")?;
    effect_handle_value(&EffectHandleInput {
        kind: parent.kind,
        scope: input.scope.clone(),
        handler_binding_ref: parent.handler_binding_ref,
        operations: input.operations.clone(),
        capability_context_ref: parent.capability_context_ref,
        context_ref: parent.context_ref,
        resource_refs: parent.resource_refs,
        not_before: parent.not_before,
        expires_at: input.expires_at.or(parent.expires_at),
        revocation_refs: parent.revocation_refs,
        transfer: input.transfer.clone(),
        parent_handle_ref: Some(parent.handle_ref),
        evidence_refs: input.evidence_refs.clone(),
    })
}

/// Whether a cleaned-up handle remains usable for live operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LiveUsability {
    Usable,
    Revoked,
}

/// Whether historical artifacts produced by a cleaned-up handle are preserved for replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ArtifactRetention {
    Preserve,
    Discard,
}

/// The cleanup of a handle's live usability; `artifact_retention` must stay
/// [`ArtifactRetention::Preserve`] for replay.
pub fn handle_cleanup_receipt_value(
    handle_ref: &str,
    action: &str,
    live_usability: LiveUsability,
    artifact_retention: ArtifactRetention,
    evidence_refs: &[String],
) -> Result<PackedValue> {
    require_ref(handle_ref, "cleanup handle ref")?;
    validate_non_empty(action, "cleanup action")?;
    validate_refs(evidence_refs, "cleanup evidence ref")?;
    Ok(record("handle-cleanup-v1", vec![
        string(EFFECT_HANDLE_CLEANUP_SCHEMA),
        text_field("handle", handle_ref),
        text_field("action", action),
        record("live-usable", vec![bool_value(BooleanAtom::from(matches!(
            live_usability,
            LiveUsability::Usable
        )))]),
        record("preserve-artifact", vec![bool_value(BooleanAtom::from(matches!(
            artifact_retention,
            ArtifactRetention::Preserve
        )))]),
        strings_field("evidence", evidence_refs),
        passing_checks(&[
            "live-usability-cleanup",
            "historical-artifact-preserved",
            "replay-evidence-retained",
        ]),
    ]))
}

pub fn parse_handle_cleanup_receipt(value: &PackedValue) -> Result<HandleCleanupReceipt> {
    let receipt = fields(value, "handle-cleanup-v1", 7)?;
    require_supported_schema(&receipt[0], EFFECT_HANDLE_CLEANUP_SCHEMA, "handle cleanup schema")?;
    let checks = passed_checks(&receipt[6])?;
    require_checks(&checks, &["live-usability-cleanup", "historical-artifact-preserved"], "handle cleanup")?;
    let should_preserve_artifact = record_bool(&receipt[4], "preserve-artifact", "cleanup preserve artifact")?;
    if !should_preserve_artifact {
        return Err(KernelError::Denied("handle cleanup must preserve historical artifacts for replay"));
    }
    Ok(HandleCleanupReceipt {
        receipt_ref: canonical_hash(value),
        handle_ref: record_ref(&receipt[1], "handle", "cleanup handle ref")?,
        action: record_text(&receipt[2], "action", "cleanup action")?,
        live_usable: record_bool(&receipt[3], "live-usable", "cleanup live usability")?,
        preserve_artifact: should_preserve_artifact,
        evidence_refs: record_refs(&receipt[5], "evidence")?,
        checks,
        value: value.clone(),
    })
}
