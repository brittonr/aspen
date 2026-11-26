//! Effect manifests, handler profiles, effect requests and responses, and binding receipts.

use molten_preserves_core::model::PackedValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredEffect {
    pub effect_id: String,
    pub operation: String,
    pub input_schema_ref: String,
    pub output_schema_ref: String,
    pub resource_class: String,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectManifestInput {
    pub artifact_kind: String,
    pub artifact_ref: String,
    pub executor_kind: String,
    pub declared_effects: Vec<DeclaredEffect>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectManifest<V = PackedValue> {
    pub manifest_ref: String,
    pub artifact_kind: String,
    pub artifact_ref: String,
    pub executor_kind: String,
    pub declared_effects: Vec<DeclaredEffect>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerProfileInput {
    pub profile: String,
    pub handler_binding_refs: Vec<String>,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerProfile<V = PackedValue> {
    pub profile_ref: String,
    pub profile: String,
    pub handler_binding_refs: Vec<String>,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRequestInput {
    pub artifact_ref: String,
    pub effect_id: String,
    pub operation: String,
    pub handler_profile: String,
    pub input_ref: String,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRequest<V = PackedValue> {
    pub request_ref: String,
    pub artifact_ref: String,
    pub effect_id: String,
    pub operation: String,
    pub handler_profile: String,
    pub input_ref: String,
    pub capability_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectResponseInput {
    pub request_ref: String,
    pub decision: String,
    pub output_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectResponse<V = PackedValue> {
    pub response_ref: String,
    pub request_ref: String,
    pub decision: String,
    pub output_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectBindingReceiptInput {
    pub decision: String,
    pub manifest_ref: String,
    pub handler_profile_ref: String,
    pub request_ref: String,
    pub effect_id: String,
    pub operation: String,
    pub handler_profile: String,
    pub diagnostics: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectBindingReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub decision: String,
    pub manifest_ref: String,
    pub handler_profile_ref: String,
    pub request_ref: String,
    pub effect_id: String,
    pub operation: String,
    pub handler_profile: String,
    pub diagnostics: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

crate::carrier::value_carrier!(EffectManifest {
    manifest_ref,
    artifact_kind,
    artifact_ref,
    executor_kind,
    declared_effects,
    policy_refs,
    evidence_refs,
    checks,
});

crate::carrier::value_carrier!(HandlerProfile {
    profile_ref,
    profile,
    handler_binding_refs,
    policy_ref,
    capability_context_ref,
    resource_refs,
    evidence_refs,
    checks,
});

crate::carrier::value_carrier!(EffectRequest {
    request_ref,
    artifact_ref,
    effect_id,
    operation,
    handler_profile,
    input_ref,
    capability_refs,
    evidence_refs,
    checks,
});

crate::carrier::value_carrier!(EffectResponse {
    response_ref,
    request_ref,
    decision,
    output_ref,
    diagnostics,
    evidence_refs,
    checks,
});

crate::carrier::value_carrier!(EffectBindingReceipt {
    receipt_ref,
    decision,
    manifest_ref,
    handler_profile_ref,
    request_ref,
    effect_id,
    operation,
    handler_profile,
    diagnostics,
    evidence_refs,
    checks,
});
