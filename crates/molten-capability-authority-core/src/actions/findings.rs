//! Denial diagnostics for effect requests, handler-profile admission, and profile replay bindings.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The facts handler-profile admission compares against the parsed profile and manifest.
#[derive(Debug, Clone, Copy)]
pub struct HandlerProfileCurrentness<'a> {
    pub supported_effects: &'a [DeclaredEffect],
    pub current_policy_ref: &'a str,
    pub current_capability_context_ref: &'a str,
    pub evidence_refs: &'a [String],
}

pub fn handler_profile_admission_diagnostics<V>(
    manifest: &EffectManifest<V>,
    profile: &HandlerProfile<V>,
    current: HandlerProfileCurrentness<'_>,
) -> Vec<String> {
    let checks = [
        (profile.policy_ref != current.current_policy_ref, "handler profile admission policy ref is stale"),
        (
            profile.capability_context_ref != current.current_capability_context_ref,
            "handler profile admission capability context is stale or revoked",
        ),
        (profile.handler_binding_refs.is_empty(), "handler profile admission requires handler binding refs"),
        (profile.resource_refs.is_empty(), "handler profile admission requires resource bounds"),
        (current.evidence_refs.is_empty(), "handler profile admission requires evidence refs"),
    ];
    let failed = checks.into_iter().filter(|(is_failed, _)| *is_failed).map(|(_, text)| String::from(text));
    failed.chain(effect_support_diagnostics(manifest, current.supported_effects)).collect()
}

/// One diagnostic per declared effect, in manifest order, that the supported set lacks or
/// supports only with a different schema, resource class, or capability set.
pub fn effect_support_diagnostics<V>(
    manifest: &EffectManifest<V>,
    supported_effects: &[DeclaredEffect],
) -> Vec<String> {
    manifest
        .declared_effects
        .iter()
        .filter_map(|declared| effect_support_diagnostic(declared, supported_effects))
        .collect()
}

fn effect_support_diagnostic(declared: &DeclaredEffect, supported_effects: &[DeclaredEffect]) -> Option<String> {
    let mut candidates = supported_effects
        .iter()
        .filter(|supported| supported.effect_id == declared.effect_id && supported.operation == declared.operation)
        .peekable();
    let (effect_id, operation) = (&declared.effect_id, &declared.operation);
    if candidates.peek().is_none() {
        return Some(format!("handler profile does not support declared effect {effect_id} operation {operation}"));
    }
    if candidates.any(|supported| effect_support_matches(declared, supported)) {
        return None;
    }
    Some(format!(
        "handler profile schema/resource/capability mismatch for effect {effect_id} operation {operation}"
    ))
}

fn effect_support_matches(declared: &DeclaredEffect, supported: &DeclaredEffect) -> bool {
    declared.input_schema_ref == supported.input_schema_ref
        && declared.output_schema_ref == supported.output_schema_ref
        && declared.resource_class == supported.resource_class
        && declared.capability_refs == supported.capability_refs
}

pub fn declared_effect_for_request<'a, V>(
    manifest: &'a EffectManifest<V>,
    request: &EffectRequest<V>,
) -> Option<&'a DeclaredEffect> {
    manifest
        .declared_effects
        .iter()
        .find(|effect| effect.effect_id == request.effect_id && effect.operation == request.operation)
}

/// One diagnostic per capability the declared effect requires and the request does not carry.
pub fn missing_grant_diagnostics<V>(effect: &DeclaredEffect, request: &EffectRequest<V>) -> Vec<String> {
    effect
        .capability_refs
        .iter()
        .filter(|required| !request.capability_refs.contains(required))
        .map(|_| {
            format!(
                "effect request missing required capability for effect {} operation {}",
                effect.effect_id, effect.operation
            )
        })
        .collect()
}

/// A manifest or handler-profile ref that changed from its expected value needs compatibility
/// evidence.
pub fn effect_profile_replay_binding_diagnostics(input: &EffectProfileReplayBindingInput) -> Vec<String> {
    if input.compatibility_ref.is_some() {
        return Vec::new();
    }
    let is_drifted = |expected: Option<&str>, actual: &str| expected.is_some_and(|expected| expected != actual);
    let diagnostics: Vec<String> = [
        (
            is_drifted(input.expected_manifest_ref.as_deref(), &input.effect_manifest_ref),
            "effect profile binding manifest ref changed without compatibility evidence",
        ),
        (
            is_drifted(input.expected_handler_profile_ref.as_deref(), &input.handler_profile_ref),
            "effect profile binding handler profile ref changed without compatibility evidence",
        ),
    ]
    .into_iter()
    .filter(|(is_drifted, _)| *is_drifted)
    .map(|(_, text)| String::from(text))
    .collect();
    debug_assert!(input.compatibility_ref.is_none());
    debug_assert!(diagnostics.len() <= 2);
    diagnostics
}

/// Metadata that claims Unison runtime compatibility; Unison abilities are prior art only.
pub fn unison_effect_compatibility_claim_diagnostics(metadata: &str) -> Vec<String> {
    let lower = metadata.to_ascii_lowercase();
    [
        "unison-compatible",
        "unison runtime compatibility",
        "compatible with unison runtime",
    ]
    .into_iter()
    .filter(|marker| lower.contains(marker))
    .map(|_| String::from("Molten effect manifests treat Unison abilities as prior art only"))
    .collect()
}
