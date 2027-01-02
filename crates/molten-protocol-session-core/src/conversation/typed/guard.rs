//! Role-scoped payload access and the ChoRus dependency boundary of the typed protocol facade.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Result<T, E = crate::denial::KernelError> = crate::denial::Result<T, E>;

const PROTOCOL_FACADE_FORBIDDEN_DEPENDENCY_MARKERS: &[&str] = &[
    "chorus_lib",
    "chorus-http",
    "chorus_http",
    "chorus-local",
    "chorus_local",
    "chorus_transport",
];

/// A payload located at one role: only that role may read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedPayload {
    pub owner_role: String,
    pub payload_tag: String,
    pub payload_ref: String,
}

#[derive(Debug, Clone, Copy)]
pub struct FacadePayloadAccessInput<'a> {
    pub payload: &'a LocatedPayload,
    pub local_role: &'a str,
    pub expected_payload_tag: &'a str,
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadePayloadAccessDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub payload_ref: Option<String>,
}

/// Releases a located payload's ref only to its owner role, for the expected tag, with evidence.
pub fn evaluate_facade_payload_access(input: FacadePayloadAccessInput<'_>) -> Result<FacadePayloadAccessDecision> {
    crate::rules::validate_name(
        &input.payload.owner_role,
        molten_preserves_core::view::FieldLabel("protocol facade payload owner role"),
    )?;
    crate::rules::validate_name(
        &input.payload.payload_tag,
        molten_preserves_core::view::FieldLabel("protocol facade payload tag"),
    )?;
    crate::rules::validate_name(
        input.local_role,
        molten_preserves_core::view::FieldLabel("protocol facade local role"),
    )?;
    crate::rules::validate_name(
        input.expected_payload_tag,
        molten_preserves_core::view::FieldLabel("protocol facade expected payload tag"),
    )?;
    crate::rules::require_ref(
        &input.payload.payload_ref,
        molten_preserves_core::view::FieldLabel("protocol facade payload ref"),
    )?;
    crate::rules::validate_refs(input.evidence_refs, "protocol facade payload evidence ref")?;
    let mut diagnostics = Vec::with_capacity(3);
    if input.payload.owner_role != input.local_role {
        diagnostics.push("protocol facade payload owner role mismatch".to_string());
    }
    if input.payload.payload_tag != input.expected_payload_tag {
        diagnostics.push("protocol facade payload tag mismatch".to_string());
    }
    if input.evidence_refs.is_empty() {
        diagnostics.push("protocol facade payload access requires evidence".to_string());
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let payload_ref = if diagnostics.is_empty() {
        Some(input.payload.payload_ref.clone())
    } else {
        None
    };
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert_eq!(payload_ref.is_some(), decision == "pass");
    Ok(FacadePayloadAccessDecision {
        decision: decision.to_string(),
        diagnostics,
        payload_ref,
    })
}

/// Cargo manifest and lockfile contents checked by [`facade_dependency_boundary_diagnostics`].
#[derive(Clone, Copy, Debug)]
pub struct DependencySources<'a> {
    pub cargo_manifest: &'a str,
    pub cargo_lock: &'a str,
}

/// One diagnostic per ChoRus dependency marker found in the Cargo manifest or lockfile text.
// r[impl molten.choreography.chorus_design_reference]
pub fn facade_dependency_boundary_diagnostics(sources: DependencySources<'_>) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(PROTOCOL_FACADE_FORBIDDEN_DEPENDENCY_MARKERS.len());
    for marker in PROTOCOL_FACADE_FORBIDDEN_DEPENDENCY_MARKERS {
        let marker_label = molten_preserves_core::view::FieldLabel(marker);
        if contains_dependency_marker(sources.cargo_manifest, marker_label)
            || contains_dependency_marker(sources.cargo_lock, marker_label)
        {
            diagnostics.push(format!("protocol facade dependency boundary forbids ChoRus dependency marker {marker}"));
        }
    }
    diagnostics
}

fn contains_dependency_marker(text: &str, marker: molten_preserves_core::view::FieldLabel<'_>) -> bool {
    text.to_ascii_lowercase().contains(&marker.as_str().to_ascii_lowercase())
}
