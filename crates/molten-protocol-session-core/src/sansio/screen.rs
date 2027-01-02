//! The pure decision rules of a sans-I/O transition: input shape, and the diagnostics that deny it.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Input = super::model::Input;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;

/// The unsorted diagnostics that deny `input`; empty when the transition passes.
// r[impl molten.runtime_patterns.sans_io_explicit_inputs]
pub fn transition_diagnostics(input: &Input) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(7);
    if input.event.malformed {
        diagnostics.push("malformed-protocol-message".to_string());
    }
    if input.event.sequence > input.state.sequence.saturating_add(super::MAX_SEQUENCE_ADVANCE) {
        diagnostics.push("protocol-sequence-gap".to_string());
    }
    if input.event.sequence <= input.state.sequence && input.event.event_kind != super::EVENT_CLOSE {
        diagnostics.push("protocol-replay-or-stale-sequence".to_string());
    }
    if input.event.requires_authority && input.facts.authority_refs.is_empty() {
        diagnostics.push("missing-explicit-authority-fact".to_string());
    }
    if input.event.requires_policy && input.facts.policy_refs.is_empty() {
        diagnostics.push("missing-explicit-policy-fact".to_string());
    }
    if input.event.requires_replay && input.facts.replay_refs.is_empty() {
        diagnostics.push("missing-explicit-replay-fact".to_string());
    }
    if input.state.phase == super::PHASE_CLOSED && input.event.event_kind != super::EVENT_OPEN {
        diagnostics.push("closed-protocol-transition-denied".to_string());
    }
    debug_assert!(diagnostics.len() <= 7);
    debug_assert!(!input.event.malformed || !diagnostics.is_empty());
    diagnostics
}

/// The phase a passing transition moves the protocol to.
pub fn next_phase(input: &Input) -> &str {
    match input.event.event_kind.as_str() {
        super::EVENT_OPEN | super::EVENT_MESSAGE => super::PHASE_ACTIVE,
        super::EVENT_CLOSE => super::PHASE_CLOSED,
        _ => input.state.phase.as_str(),
    }
}

pub fn validate_phase(phase: &str) -> Result<()> {
    match phase {
        super::PHASE_INIT | super::PHASE_ACTIVE | super::PHASE_CLOSED => Ok(()),
        other => Err(KernelError::artifact(format!("unsupported protocol phase {other}"))),
    }
}

pub fn validate_event_kind(kind: &str) -> Result<()> {
    match kind {
        super::EVENT_OPEN | super::EVENT_MESSAGE | super::EVENT_CLOSE => Ok(()),
        other => Err(KernelError::artifact(format!("unsupported protocol event kind {other}"))),
    }
}

pub fn validate_text(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(KernelError::artifact(format!("{} must not be empty", label.as_str())))
    } else {
        Ok(())
    }
}
