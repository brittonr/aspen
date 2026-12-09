//! Role-scoped payload access and the ChoRus dependency boundary of the typed protocol facade.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Result<T, E = crate::denial::ProtocolError> = crate::denial::Result<T, E>;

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
pub struct ProtocolLocatedPayload {
    pub owner_role: String,
    pub payload_tag: String,
    pub payload_ref: String,
}

#[derive(Debug, Clone, Copy)]
pub struct ProtocolFacadePayloadAccessInput<'a> {
    pub payload: &'a ProtocolLocatedPayload,
    pub local_role: &'a str,
    pub expected_payload_tag: &'a str,
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolFacadePayloadAccessDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub payload_ref: Option<String>,
}

/// Releases a located payload's ref only to its owner role, for the expected tag, with evidence.
pub fn evaluate_protocol_facade_payload_access(
    input: ProtocolFacadePayloadAccessInput<'_>,
) -> Result<ProtocolFacadePayloadAccessDecision> {
    crate::rules::validate_name(&input.payload.owner_role, "protocol facade payload owner role")?;
    crate::rules::validate_name(&input.payload.payload_tag, "protocol facade payload tag")?;
    crate::rules::validate_name(input.local_role, "protocol facade local role")?;
    crate::rules::validate_name(input.expected_payload_tag, "protocol facade expected payload tag")?;
    crate::rules::require_ref(&input.payload.payload_ref, "protocol facade payload ref")?;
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
    Ok(ProtocolFacadePayloadAccessDecision {
        decision: decision.to_string(),
        diagnostics,
        payload_ref,
    })
}

/// One diagnostic per ChoRus dependency marker found in the Cargo manifest or lockfile text.
// r[impl molten.choreography.chorus_design_reference]
pub fn protocol_facade_dependency_boundary_diagnostics(cargo_manifest: &str, cargo_lock: &str) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(PROTOCOL_FACADE_FORBIDDEN_DEPENDENCY_MARKERS.len());
    for marker in PROTOCOL_FACADE_FORBIDDEN_DEPENDENCY_MARKERS {
        if contains_dependency_marker(cargo_manifest, marker) || contains_dependency_marker(cargo_lock, marker) {
            diagnostics.push(format!("protocol facade dependency boundary forbids ChoRus dependency marker {marker}"));
        }
    }
    diagnostics
}

fn contains_dependency_marker(text: &str, marker: &str) -> bool {
    text.to_ascii_lowercase().contains(&marker.to_ascii_lowercase())
}
