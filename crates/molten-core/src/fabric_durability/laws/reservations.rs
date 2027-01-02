//! Effect transaction reservation and phase changes.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_durability.effect_transaction]
// r[impl molten.fabric_durability.uncertain_outcomes]
pub fn apply_effect_transaction(
    profile: &DurableStateProfile,
    state: &DurableState,
    command: &EffectTransactionCommand,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let mut issues = state_issues(profile, state);
    let generation = effect_generation(command);
    validate_generation(state, generation, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(issues.is_empty());
    debug_assert_eq!(generation, state.descriptor.generation);

    match command {
        EffectTransactionCommand::Reserve {
            transaction_id,
            generation,
            operation_ref,
            expires_at_tick,
            profile: effect_profile,
        } => reserve_effect(
            state,
            &ReservationInput {
                transaction_id,
                generation: *generation,
                operation_ref,
                expires_at_tick: *expires_at_tick,
                effect_profile,
            },
            profile,
        ),
        EffectTransactionCommand::Commit { transaction_id, .. } => {
            transition_effect(state, transaction_id, EffectAction::Commit, None)
        }
        EffectTransactionCommand::Abort { transaction_id, .. } => {
            transition_effect(state, transaction_id, EffectAction::Abort, None)
        }
        EffectTransactionCommand::Expire {
            transaction_id,
            observed_tick,
            ..
        } => transition_effect(state, transaction_id, EffectAction::Expire, Some(*observed_tick)),
        EffectTransactionCommand::MarkUncertain { transaction_id, .. } => {
            transition_effect(state, transaction_id, EffectAction::MarkUncertain, None)
        }
        EffectTransactionCommand::Reconcile {
            transaction_id,
            committed,
            ..
        } => transition_effect(state, transaction_id, EffectAction::Reconcile(*committed), None),
    }
}

/// The fields of one reservation command.
struct ReservationInput<'a> {
    transaction_id: &'a str,
    generation: u64,
    operation_ref: &'a str,
    expires_at_tick: Option<u64>,
    effect_profile: &'a EffectTransactionProfile,
}

fn reserve_effect(
    state: &DurableState,
    input: &ReservationInput<'_>,
    profile: &DurableStateProfile,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let ReservationInput {
        transaction_id,
        generation,
        operation_ref,
        expires_at_tick,
        effect_profile,
    } = *input;
    let mut issues = Vec::new();
    if transaction_id.is_empty() {
        issues.push(DurabilityIssue::EmptyField("effect-transaction-id"));
    }
    if !crate::fabric::valid_blake3_ref(operation_ref) {
        issues.push(DurabilityIssue::MalformedContentRef("effect-operation-ref"));
    }
    if state.effects.contains_key(transaction_id) {
        issues.push(DurabilityIssue::EffectAlreadyExists);
    }
    let projected = length_u64(state.effects.len()).saturating_add(SINGLE_AFFECTED_ITEM);
    if projected > profile.max_effect_transactions {
        issues.push(DurabilityIssue::EffectLimitExceeded);
    }
    if effect_profile.expiring != expires_at_tick.is_some() {
        issues.push(DurabilityIssue::MalformedField("effect-expiry"));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut next = state.clone();
    next.effects.insert(transaction_id.to_string(), EffectTransactionState {
        transaction_id: transaction_id.to_string(),
        generation,
        operation_ref: operation_ref.to_string(),
        phase: EffectTransactionPhase::Reserved,
        expires_at_tick,
        profile: effect_profile.clone(),
    });
    debug_assert!(next.effects.contains_key(transaction_id));
    debug_assert!(length_u64(next.effects.len()) <= profile.max_effect_transactions);
    Ok(effect_transition(next, "effect-reserve", MutationOutcome::Durable, false))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum EffectAction {
    Commit,
    Abort,
    Expire,
    MarkUncertain,
    Reconcile(bool),
}

fn transition_effect(
    state: &DurableState,
    transaction_id: &str,
    action: EffectAction,
    observed_tick: Option<u64>,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let Some(current) = state.effects.get(transaction_id) else {
        return Err(vec![DurabilityIssue::EffectNotFound]);
    };
    if current.phase.is_terminal() {
        let is_duplicate = matches!(
            (current.phase, action),
            (EffectTransactionPhase::Committed, EffectAction::Commit)
                | (EffectTransactionPhase::Aborted, EffectAction::Abort)
                | (EffectTransactionPhase::Expired, EffectAction::Expire)
                | (EffectTransactionPhase::ReconciledCommitted, EffectAction::Reconcile(true))
                | (EffectTransactionPhase::ReconciledAborted, EffectAction::Reconcile(false))
        );
        if is_duplicate && current.profile.idempotent_commit {
            return Ok(effect_transition(
                state.clone(),
                "effect-duplicate-terminal",
                MutationOutcome::DuplicateTerminal,
                false,
            ));
        }
        return Err(vec![DurabilityIssue::EffectTerminal(current.phase)]);
    }

    let next_phase = resolve_next_effect_phase(current, action, observed_tick)?;
    let mut next = state.clone();
    let effect = next.effects.get_mut(transaction_id).ok_or_else(|| vec![DurabilityIssue::EffectNotFound])?;
    effect.phase = next_phase;
    let is_uncertain = next_phase == EffectTransactionPhase::Uncertain;
    debug_assert!(!current.phase.is_terminal());
    debug_assert_eq!(next.effects.get(transaction_id).map(|effect| effect.phase), Some(next_phase));
    Ok(effect_transition(
        next,
        match action {
            EffectAction::Commit => "effect-commit",
            EffectAction::Abort => "effect-abort",
            EffectAction::Expire => "effect-expire",
            EffectAction::MarkUncertain => "effect-uncertain",
            EffectAction::Reconcile(_) => "effect-reconcile",
        },
        if is_uncertain {
            MutationOutcome::Uncertain
        } else {
            MutationOutcome::Durable
        },
        is_uncertain,
    ))
}

fn resolve_next_effect_phase(
    current: &EffectTransactionState,
    action: EffectAction,
    observed_tick: Option<u64>,
) -> Result<EffectTransactionPhase, Vec<DurabilityIssue>> {
    match action {
        EffectAction::Commit if current.phase == EffectTransactionPhase::Reserved => {
            Ok(EffectTransactionPhase::Committed)
        }
        EffectAction::Abort if current.phase == EffectTransactionPhase::Reserved => Ok(EffectTransactionPhase::Aborted),
        EffectAction::Expire if current.phase == EffectTransactionPhase::Reserved => {
            let Some(expires_at) = current.expires_at_tick else {
                return Err(vec![DurabilityIssue::EffectNotExpired]);
            };
            if observed_tick.is_none_or(|tick| tick < expires_at) {
                return Err(vec![DurabilityIssue::EffectNotExpired]);
            }
            Ok(EffectTransactionPhase::Expired)
        }
        EffectAction::MarkUncertain if current.phase == EffectTransactionPhase::Reserved => {
            Ok(EffectTransactionPhase::Uncertain)
        }
        EffectAction::Reconcile(committed) if current.phase == EffectTransactionPhase::Uncertain => Ok(if committed {
            EffectTransactionPhase::ReconciledCommitted
        } else {
            EffectTransactionPhase::ReconciledAborted
        }),
        EffectAction::Commit
        | EffectAction::Abort
        | EffectAction::Expire
        | EffectAction::MarkUncertain
        | EffectAction::Reconcile(_) => Err(vec![DurabilityIssue::EffectReconciliationRequired]),
    }
}

fn effect_transition(
    next: DurableState,
    operation: &str,
    outcome: MutationOutcome,
    reconciliation_required: bool,
) -> DurableTransition {
    DurableTransition {
        next,
        outcome,
        operation: operation.to_string(),
        affected_items: SINGLE_AFFECTED_ITEM,
        affected_bytes: 0,
        retry_safe: outcome == MutationOutcome::DuplicateTerminal,
        reconciliation_required,
    }
}

fn effect_generation(command: &EffectTransactionCommand) -> u64 {
    match command {
        EffectTransactionCommand::Reserve { generation, .. }
        | EffectTransactionCommand::Commit { generation, .. }
        | EffectTransactionCommand::Abort { generation, .. }
        | EffectTransactionCommand::Expire { generation, .. }
        | EffectTransactionCommand::MarkUncertain { generation, .. }
        | EffectTransactionCommand::Reconcile { generation, .. } => *generation,
    }
}
