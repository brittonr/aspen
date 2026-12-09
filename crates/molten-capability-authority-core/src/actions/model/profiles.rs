//! Handler-profile admission receipts and effect-profile replay bindings.

use molten_preserves_core::model::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerProfileAdmissionInput<V = PackedValue> {
    pub manifest: V,
    pub handler_profile: V,
    pub supported_effects: Vec<DeclaredEffect>,
    pub determinism_class: String,
    pub replay_class: String,
    pub current_policy_ref: String,
    pub current_capability_context_ref: String,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerProfileAdmissionReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub decision: String,
    pub manifest_ref: String,
    pub handler_profile_ref: String,
    pub handler_profile: String,
    pub supported_effect_count: usize,
    pub determinism_class: String,
    pub replay_class: String,
    pub policy_ref: String,
    pub capability_context_ref: String,
    pub resource_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectProfileReplayBindingInput {
    pub integration_kind: String,
    pub subject_ref: String,
    pub effect_manifest_ref: String,
    pub handler_profile_ref: String,
    pub profile_admission_ref: String,
    pub expected_manifest_ref: Option<String>,
    pub expected_handler_profile_ref: Option<String>,
    pub compatibility_ref: Option<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectProfileReplayBinding<V = PackedValue> {
    pub binding_ref: String,
    pub decision: String,
    pub integration_kind: String,
    pub subject_ref: String,
    pub effect_manifest_ref: String,
    pub handler_profile_ref: String,
    pub profile_admission_ref: String,
    pub compatibility_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

value_carrier!(HandlerProfileAdmissionReceipt {
    receipt_ref,
    decision,
    manifest_ref,
    handler_profile_ref,
    handler_profile,
    supported_effect_count,
    determinism_class,
    replay_class,
    policy_ref,
    capability_context_ref,
    resource_refs,
    diagnostics,
    evidence_refs,
    checks,
});

value_carrier!(EffectProfileReplayBinding {
    binding_ref,
    decision,
    integration_kind,
    subject_ref,
    effect_manifest_ref,
    handler_profile_ref,
    profile_admission_ref,
    compatibility_ref,
    diagnostics,
    evidence_refs,
    checks,
});
