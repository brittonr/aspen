//! Handler bindings, effect handles, and the request a handle is validated against.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectScope {
    pub run_ref: String,
    pub session_ref: String,
    pub actor_ref: Option<String>,
    pub turn_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerBindingInput {
    pub profile: String,
    pub scope: EffectScope,
    pub adapter_kind: String,
    pub adapter_ref: String,
    pub executor_preflight_ref: Option<String>,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub context_ref: Option<String>,
    pub resource_refs: Vec<String>,
    pub operations: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerBinding<V = PackedValue> {
    pub binding_ref: String,
    pub profile: String,
    pub scope: EffectScope,
    pub adapter_kind: String,
    pub adapter_ref: String,
    pub executor_preflight_ref: Option<String>,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub context_ref: Option<String>,
    pub resource_refs: Vec<String>,
    pub operations: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectHandleInput {
    pub kind: String,
    pub scope: EffectScope,
    pub handler_binding_ref: String,
    pub operations: Vec<String>,
    pub capability_context_ref: String,
    pub context_ref: Option<String>,
    pub resource_refs: Vec<String>,
    pub not_before: Option<u64>,
    pub expires_at: Option<u64>,
    pub revocation_refs: Vec<String>,
    pub transfer: String,
    pub parent_handle_ref: Option<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectHandle<V = PackedValue> {
    pub handle_ref: String,
    pub kind: String,
    pub scope: EffectScope,
    pub handler_binding_ref: String,
    pub operations: Vec<String>,
    pub capability_context_ref: String,
    pub context_ref: Option<String>,
    pub resource_refs: Vec<String>,
    pub not_before: Option<u64>,
    pub expires_at: Option<u64>,
    pub revocation_refs: Vec<String>,
    pub transfer: String,
    pub parent_handle_ref: Option<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectHandleRequest<'a> {
    pub kind: &'a str,
    pub operation: &'a str,
    pub run_ref: &'a str,
    pub session_ref: &'a str,
    pub actor_ref: Option<&'a str>,
    pub turn_ref: Option<&'a str>,
    pub policy_ref: &'a str,
    pub capability_context_ref: &'a str,
    pub context_ref: Option<&'a str>,
    pub resource_refs: &'a [String],
    pub logical_time: u64,
    pub remote_use: bool,
    pub revoked_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectHandleValidation {
    pub handler_binding_ref: String,
    pub handle_ref: String,
    pub checks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandleAttenuationInput {
    pub scope: EffectScope,
    pub operations: Vec<String>,
    pub expires_at: Option<u64>,
    pub transfer: String,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandleCleanupReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub handle_ref: String,
    pub action: String,
    pub live_usable: bool,
    pub preserve_artifact: bool,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

value_carrier!(HandlerBinding {
    binding_ref,
    profile,
    scope,
    adapter_kind,
    adapter_ref,
    executor_preflight_ref,
    policy_ref,
    capability_context_ref,
    context_ref,
    resource_refs,
    operations,
    evidence_refs,
    checks,
});

value_carrier!(EffectHandle {
    handle_ref,
    kind,
    scope,
    handler_binding_ref,
    operations,
    capability_context_ref,
    context_ref,
    resource_refs,
    not_before,
    expires_at,
    revocation_refs,
    transfer,
    parent_handle_ref,
    evidence_refs,
    checks,
});

value_carrier!(HandleCleanupReceipt {
    receipt_ref,
    handle_ref,
    action,
    live_usable,
    preserve_artifact,
    evidence_refs,
    checks,
});
