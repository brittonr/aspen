//! Compound handler profiles and reviewed dynamic operation records.

use molten_preserves_core::model::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompoundHandlerProfileInput {
    pub profile: String,
    pub scope: EffectScope,
    pub handler_binding_refs: Vec<String>,
    pub child_handle_refs: Vec<String>,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub context_ref: Option<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompoundHandlerProfile<V = PackedValue> {
    pub profile_ref: String,
    pub profile: String,
    pub scope: EffectScope,
    pub handler_binding_refs: Vec<String>,
    pub child_handle_refs: Vec<String>,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub context_ref: Option<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicOperationRecordInput {
    pub operation: String,
    pub adapter_ref: String,
    pub callable_ref: String,
    pub request_ref: String,
    pub response_ref: String,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicOperationRecord<V = PackedValue> {
    pub record_ref: String,
    pub operation: String,
    pub adapter_ref: String,
    pub callable_ref: String,
    pub request_ref: String,
    pub response_ref: String,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

value_carrier!(CompoundHandlerProfile {
    profile_ref,
    profile,
    scope,
    handler_binding_refs,
    child_handle_refs,
    policy_ref,
    capability_context_ref,
    context_ref,
    resource_refs,
    evidence_refs,
    checks,
});

value_carrier!(DynamicOperationRecord {
    record_ref,
    operation,
    adapter_ref,
    callable_ref,
    request_ref,
    response_ref,
    policy_ref,
    capability_context_ref,
    resource_refs,
    evidence_refs,
    checks,
});
