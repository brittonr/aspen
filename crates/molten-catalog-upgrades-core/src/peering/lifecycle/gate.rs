//! Session transition guards: the reviewed transition table and the evidence each event needs.

use molten_preserves_core::bounded::*;

use super::*;
use crate::failure::*;
use crate::peering::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The parts of a transition input the guards read.
#[derive(Clone, Copy)]
pub(super) struct TransitionView<'a> {
    prior_state: StateKind,
    event: EventKind,
    target: StateKind,
    prior_topic: &'a str,
    observed_topic: &'a str,
    at_tick: u64,
    bootstrap_refs: &'a [String],
    authority_refs: &'a [String],
    required_bootstrap_ref: Option<&'a String>,
    required_authority_ref: Option<&'a String>,
    required_recovery_ref: Option<&'a String>,
    revocation_ref: Option<&'a String>,
}

pub(super) fn transition_view(input: &TransitionInput) -> TransitionView<'_> {
    TransitionView {
        prior_state: input.prior.state,
        event: input.event,
        target: input.target,
        prior_topic: &input.prior.topic,
        observed_topic: &input.observed_topic,
        at_tick: input.at_tick,
        bootstrap_refs: &input.prior.bootstrap_refs,
        authority_refs: &input.prior.authority_refs,
        required_bootstrap_ref: input.required_bootstrap_ref.as_ref(),
        required_authority_ref: input.required_authority_ref.as_ref(),
        required_recovery_ref: input.required_recovery_ref.as_ref(),
        revocation_ref: input.revocation_ref.as_ref(),
    }
}

/// Every guard the transition fails, in the reviewed order.
pub(super) fn collect_transition_diagnostics(
    input: TransitionView<'_>,
    diagnostics: &mut impl VecSink<String>,
) -> Result<()> {
    let failed = [
        (input.observed_topic != input.prior_topic, "wrong topic for peer session"),
        (
            !transition_allowed(input.prior_state, input.event, input.target),
            "peer session transition is not in reviewed table",
        ),
        (
            is_terminal_or_quarantined(input.prior_state) && input.event != EventKind::Recover,
            "terminal or quarantined peer session requires recovery transition",
        ),
        (
            input.event == EventKind::Admit && missing(input.required_bootstrap_ref, input.bootstrap_refs),
            "missing bootstrap admission",
        ),
        (
            input.event == EventKind::Connect && missing(input.required_authority_ref, input.authority_refs),
            "missing authority grant",
        ),
        (
            input.event == EventKind::Connect && input.required_authority_ref.is_none(),
            "transport observation is not peer authority",
        ),
        (input.event == EventKind::Expire && input.at_tick == 0, "stale ticket requires nonzero expiry tick"),
        (
            input.event == EventKind::Revoke && input.revocation_ref.is_none(),
            "revocation transition requires revocation evidence",
        ),
        (
            input.event == EventKind::Recover && input.required_recovery_ref.is_none(),
            "recovery transition requires recovery evidence",
        ),
    ];
    failed
        .iter()
        .filter(|(is_failed, _)| *is_failed)
        .try_for_each(|(_, diagnostic)| push_diagnostic(diagnostics, diagnostic))
}

/// The supplied guard references, each a canonical content reference.
pub(super) fn collect_transition_guard_refs(
    input: TransitionView<'_>,
    guard_refs: &mut impl VecSink<String>,
) -> Result<()> {
    [
        input.required_bootstrap_ref,
        input.required_authority_ref,
        input.required_recovery_ref,
        input.revocation_ref,
    ]
    .into_iter()
    .flatten()
    .try_for_each(|reference| push_guard_ref(guard_refs, reference))
}

fn transition_allowed(prior: StateKind, event: EventKind, target: StateKind) -> bool {
    matches!(
        (prior, event, target),
        (StateKind::Discovered, EventKind::Invite, StateKind::Invited)
            | (StateKind::Invited, EventKind::HandshakeStart, StateKind::Handshaking)
            | (StateKind::Handshaking, EventKind::NegotiationPass, StateKind::Negotiated)
            | (StateKind::Negotiated, EventKind::Admit, StateKind::Admitted)
            | (StateKind::Admitted, EventKind::Connect, StateKind::Connected)
            | (StateKind::Connected, EventKind::Expire, StateKind::Expired)
            | (StateKind::Connected, EventKind::Revoke, StateKind::Revoked)
            | (_, EventKind::Quarantine, StateKind::Quarantined)
            | (StateKind::Expired, EventKind::Recover, StateKind::Invited)
            | (StateKind::Quarantined, EventKind::Recover, StateKind::Invited)
    )
}

fn is_terminal_or_quarantined(state: StateKind) -> bool {
    matches!(state, StateKind::Expired | StateKind::Revoked | StateKind::Quarantined)
}

fn missing(required: Option<&String>, available: &[String]) -> bool {
    required.is_some_and(|reference| !available.iter().any(|value| value == reference))
}

fn push_diagnostic(diagnostics: &mut impl VecSink<String>, diagnostic: &str) -> Result<()> {
    Ok(push(diagnostics, diagnostic.to_string(), MAX_PEER_SESSION_DIAGNOSTICS, "peer session diagnostics")?)
}

fn push_guard_ref(guard_refs: &mut impl VecSink<String>, reference: &str) -> Result<()> {
    validate_ref(reference)?;
    Ok(push(guard_refs, reference.to_string(), MAX_PEER_SESSION_GUARD_REFS, "peer session guard refs")?)
}
