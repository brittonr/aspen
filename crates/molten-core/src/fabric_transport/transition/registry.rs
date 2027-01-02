//! Protocol registration, ownership transfer, drain, and listener cleanup.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn register_protocol(
    step: Step<'_>,
    descriptor: &ProtocolDescriptor,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    validate_protocol_descriptor(step.profile, descriptor)?;
    let mut issues = Vec::new();
    if step.state.protocols.contains_key(&descriptor.alpn) {
        issues.push(TransportIssue::DuplicateProtocol);
    }
    if step.state.protocols.values().any(|registered| {
        registered.descriptor.protocol_id == descriptor.protocol_id
            && registered.descriptor.version == descriptor.version
    }) {
        issues.push(TransportIssue::ConflictingProtocolIdentity);
    }
    let listener_count = count_active_protocols(step.state)?;
    if listener_count >= step.profile.limits.max_listeners {
        issues.push(TransportIssue::ListenerLimitExceeded);
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut next = step.state.clone();
    next.protocols.insert(descriptor.alpn.clone(), RegisteredProtocol {
        descriptor: descriptor.clone(),
        phase: ProtocolRegistrationPhase::Active,
        latest_evidence_ref: None,
    });
    next.counters.registrations = increment(next.counters.registrations)?;
    debug_assert!(next.protocols.contains_key(&descriptor.alpn));
    debug_assert!(listener_count < step.profile.limits.max_listeners);
    applied(
        next,
        event(
            TransportEventKind::ProtocolRegistered,
            step,
            &descriptor.protocol_id,
            EventScope::protocol(descriptor.generation),
        ),
    )
}

pub(super) fn transfer_protocol(
    step: Step<'_>,
    descriptor: &ProtocolDescriptor,
    prior_generation: u64,
    cleanup_evidence_ref: &str,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    validate_protocol_descriptor(step.profile, descriptor)?;
    let mut issues = Vec::new();
    if !crate::fabric::valid_blake3_ref(cleanup_evidence_ref) {
        issues.push(TransportIssue::CleanupEvidenceRequired);
    }
    let Some(current) = step.state.protocols.get(&descriptor.alpn) else {
        issues.push(TransportIssue::UnknownProtocol);
        return Err(issues);
    };
    if current.descriptor.generation != prior_generation {
        issues.push(TransportIssue::StaleGeneration {
            active: current.descriptor.generation,
            requested: prior_generation,
        });
    }
    if descriptor.generation <= current.descriptor.generation {
        issues.push(TransportIssue::GenerationDidNotAdvance);
    }
    if descriptor.protocol_id != current.descriptor.protocol_id || descriptor.version != current.descriptor.version {
        issues.push(TransportIssue::ConflictingProtocolIdentity);
    }
    if descriptor.extension_id != current.descriptor.extension_id {
        issues.push(TransportIssue::ExtensionIdentityMismatch);
    }
    if descriptor.service_id != current.descriptor.service_id {
        issues.push(TransportIssue::ServiceIdentityMismatch);
    }
    if descriptor.registration_authority_ref != current.descriptor.registration_authority_ref {
        issues.push(TransportIssue::RegistrationAuthorityMismatch);
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut next = step.state.clone();
    next.protocols.insert(descriptor.alpn.clone(), RegisteredProtocol {
        descriptor: descriptor.clone(),
        phase: ProtocolRegistrationPhase::Active,
        latest_evidence_ref: Some(cleanup_evidence_ref.to_string()),
    });
    next.counters.ownership_transfers = increment(next.counters.ownership_transfers)?;
    debug_assert!(descriptor.generation > current.descriptor.generation);
    debug_assert!(next.protocols.contains_key(&descriptor.alpn));
    applied(
        next,
        event(
            TransportEventKind::ProtocolOwnershipTransferred,
            step,
            &descriptor.protocol_id,
            EventScope::protocol(descriptor.generation),
        ),
    )
}

#[derive(Clone, Copy)]
pub(super) struct ListenerTarget<'a> {
    pub(super) alpn: &'a str,
    pub(super) service_id: &'a str,
    pub(super) generation: u64,
}

pub(super) fn begin_drain(
    step: Step<'_>,
    target: ListenerTarget<'_>,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let registered = active_registration(step.state, target)?;
    let protocol_id = registered.descriptor.protocol_id.clone();
    let mut next = step.state.clone();
    let next_registration = next.protocols.get_mut(target.alpn).ok_or_else(|| vec![TransportIssue::UnknownProtocol])?;
    next_registration.phase = ProtocolRegistrationPhase::Draining;
    for session in next.sessions.values_mut().filter(|session| {
        session.alpn == target.alpn && session.id.generation == target.generation && !session.phase.is_terminal()
    }) {
        session.phase = SessionPhase::Draining;
    }
    applied(
        next,
        event(TransportEventKind::ListenerDraining, step, &protocol_id, EventScope::protocol(target.generation)),
    )
}

pub(super) fn cleanup_listener(
    step: Step<'_>,
    target: ListenerTarget<'_>,
    cleanup_evidence_ref: &str,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let mut issues = Vec::new();
    if !crate::fabric::valid_blake3_ref(cleanup_evidence_ref) {
        issues.push(TransportIssue::CleanupEvidenceRequired);
    }
    let Some(registered) = step.state.protocols.get(target.alpn) else {
        issues.push(TransportIssue::UnknownProtocol);
        return Err(issues);
    };
    validate_registration_scope(registered, target.service_id, target.generation, &mut issues);
    if registered.phase != ProtocolRegistrationPhase::Draining {
        issues.push(TransportIssue::ProtocolNotDraining);
    }
    if step.state.sessions.values().any(|session| {
        session.alpn == target.alpn && session.id.generation == target.generation && !session.phase.is_terminal()
    }) {
        issues.push(TransportIssue::ActiveSessionsRemain);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let protocol_id = registered.descriptor.protocol_id.clone();
    let mut next = step.state.clone();
    next.protocols.remove(target.alpn);
    debug_assert!(!next.protocols.contains_key(target.alpn));
    debug_assert_eq!(registered.phase, ProtocolRegistrationPhase::Draining);
    applied(
        next,
        event(TransportEventKind::ListenerCleaned, step, &protocol_id, EventScope::protocol(target.generation)),
    )
}

pub(super) fn validate_registration_scope(
    registered: &RegisteredProtocol,
    service_id: &str,
    generation: u64,
    issues: &mut impl VecSink<TransportIssue>,
) {
    if registered.descriptor.service_id != service_id {
        issues.push_item(TransportIssue::ServiceIdentityMismatch);
    }
    if registered.descriptor.generation != generation {
        issues.push_item(TransportIssue::StaleGeneration {
            active: registered.descriptor.generation,
            requested: generation,
        });
    }
}

fn active_registration<'a>(
    state: &'a TransportState,
    target: ListenerTarget<'_>,
) -> Result<&'a RegisteredProtocol, Vec<TransportIssue>> {
    let registered = state.protocols.get(target.alpn).ok_or_else(|| vec![TransportIssue::UnknownProtocol])?;
    let mut issues = Vec::new();
    validate_registration_scope(registered, target.service_id, target.generation, &mut issues);
    if registered.phase != ProtocolRegistrationPhase::Active {
        issues.push(TransportIssue::ProtocolDraining);
    }
    if issues.is_empty() { Ok(registered) } else { Err(issues) }
}

fn count_active_protocols(state: &TransportState) -> Result<u64, Vec<TransportIssue>> {
    count(
        state
            .protocols
            .values()
            .filter(|registered| registered.phase == ProtocolRegistrationPhase::Active)
            .count(),
    )
}
