use crate::addressable_actor::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) struct FinishInput<'a> {
    pub state: &'a EntityLedger,
    pub request: &'a EntityCall,
    pub refs: super::StepRefs,
    pub planned: super::PlannedChange,
}

pub(super) struct PreserveInput<'a> {
    pub state: &'a EntityLedger,
    pub refs: &'a super::StepRefs,
    pub decision: EntityDecision,
    pub issue: EntityError,
}

pub(super) fn finish_applied(input: FinishInput<'_>) -> EntityTransition {
    let planned = match advance_planned_state(input.state, input.request, &input.refs, input.planned) {
        Ok(planned) => planned,
        Err(issue) => {
            return preserve(PreserveInput {
                state: input.state,
                refs: &input.refs,
                decision: EntityDecision::Denied,
                issue,
            });
        }
    };
    let effects = match build_effects(&planned.next, &input.refs.request_ref, planned.effects) {
        Ok(effects) => effects,
        Err(issue) => {
            return preserve(PreserveInput {
                state: input.state,
                refs: &input.refs,
                decision: EntityDecision::Denied,
                issue,
            });
        }
    };
    let after_state_ref = identify_entity_state(&planned.next);
    debug_assert!(crate::fabric::valid_blake3_ref(&after_state_ref));
    debug_assert_eq!(
        planned.next.lifecycle_sequence,
        input.state.lifecycle_sequence.saturating_add(ADDRESSABLE_ACTOR_SEQUENCE_INCREMENT)
    );
    EntityTransition {
        schema: ACTOR_TRANSITION_SCHEMA.to_string(),
        decision: EntityDecision::Applied,
        kind: planned.kind,
        request_ref: input.refs.request_ref,
        operation_ref: input.refs.operation_ref,
        before_state_ref: input.refs.before_state_ref,
        after_state_ref,
        next_state: planned.next,
        effects,
        restored_classes: planned.restored_classes,
        issue: None,
        effects_require_fresh_admission: true,
        external_effect_retry_authorized: false,
        receipt_authority: false,
    }
}

fn advance_planned_state(
    state: &EntityLedger,
    request: &EntityCall,
    refs: &super::StepRefs,
    mut planned: super::PlannedChange,
) -> Result<super::PlannedChange, EntityError> {
    planned.next.lifecycle_sequence = state
        .lifecycle_sequence
        .checked_add(ADDRESSABLE_ACTOR_SEQUENCE_INCREMENT)
        .ok_or(EntityError::CounterOverflow)?;
    planned.next.revision = state
        .revision
        .checked_add(ADDRESSABLE_ACTOR_REVISION_INCREMENT)
        .ok_or(EntityError::CounterOverflow)?;
    planned.next.applied_operations.insert(request.operation_id.clone(), AppliedEntityOperation {
        request_ref: refs.request_ref.clone(),
        operation_ref: refs.operation_ref.clone(),
        operation_kind: request.operation.kind().to_string(),
    });
    if planned.effects.len() > MAX_ACTOR_EFFECTS_PER_TRANSITION {
        return Err(EntityError::OperationCapacityExceeded);
    }
    if !validate_entity_state(&planned.next).is_empty() {
        return Err(EntityError::StateIdentityMismatch);
    }
    debug_assert!(planned.effects.len() <= MAX_ACTOR_EFFECTS_PER_TRANSITION);
    debug_assert!(planned.next.applied_operations.contains_key(&request.operation_id));
    Ok(planned)
}

fn build_effects(
    state: &EntityLedger,
    request_ref: &str,
    drafts: Vec<super::EffectDraft>,
) -> Result<Vec<EntityEffectIntent>, EntityError> {
    let mut effects = Vec::with_capacity(drafts.len());
    for (ordinal, draft) in drafts.into_iter().enumerate() {
        effects.push(build_effect_intent(state, request_ref, ordinal, draft)?);
    }
    Ok(effects)
}

fn build_effect_intent(
    state: &EntityLedger,
    request_ref: &str,
    ordinal: usize,
    draft: super::EffectDraft,
) -> Result<EntityEffectIntent, EntityError> {
    let ordinal = u64::try_from(ordinal).map_err(|_| EntityError::CounterOverflow)?;
    let effect_ref = identify_entity_effect(EntityEffectDigestInput {
        request_ref,
        ordinal,
        kind: draft.kind,
        actor_key_ref: &state.actor_key_ref,
        profile_ref: &state.profile_ref,
        system_extension_manifest_ref: &state.system_extension_manifest_ref,
        placement_ref: &state.placement_ref,
        extension_generation: state.extension_generation,
        lifecycle_sequence: state.lifecycle_sequence,
        wake_ref: draft.wake_ref.as_deref(),
        subject_ref: draft.subject_ref.as_deref(),
    });
    debug_assert!(crate::fabric::valid_blake3_ref(&effect_ref));
    debug_assert_ne!(effect_ref, request_ref);
    Ok(EntityEffectIntent {
        schema: ACTOR_EFFECT_INTENT_SCHEMA.to_string(),
        effect_ref,
        request_ref: request_ref.to_string(),
        kind: draft.kind,
        actor_key_ref: state.actor_key_ref.clone(),
        profile_ref: state.profile_ref.clone(),
        system_extension_manifest_ref: state.system_extension_manifest_ref.clone(),
        placement_ref: state.placement_ref.clone(),
        extension_generation: state.extension_generation,
        lifecycle_sequence: state.lifecycle_sequence,
        wake_ref: draft.wake_ref,
        subject_ref: draft.subject_ref,
        requires_fresh_admission: true,
    })
}

pub(super) fn duplicate_or_deny(
    state: &EntityLedger,
    refs: &super::StepRefs,
    issue: Option<EntityError>,
) -> EntityTransition {
    match issue {
        Some(issue) => preserve(PreserveInput {
            state,
            refs,
            decision: EntityDecision::Denied,
            issue,
        }),
        None => EntityTransition {
            schema: ACTOR_TRANSITION_SCHEMA.to_string(),
            decision: EntityDecision::DuplicateReplay,
            kind: EntityTransitionKind::DuplicatePreserve,
            request_ref: refs.request_ref.clone(),
            operation_ref: refs.operation_ref.clone(),
            after_state_ref: refs.before_state_ref.clone(),
            before_state_ref: refs.before_state_ref.clone(),
            next_state: state.clone(),
            effects: Vec::new(),
            restored_classes: Vec::new(),
            issue: None,
            effects_require_fresh_admission: true,
            external_effect_retry_authorized: false,
            receipt_authority: false,
        },
    }
}

pub(super) fn preserve(input: PreserveInput<'_>) -> EntityTransition {
    EntityTransition {
        schema: ACTOR_TRANSITION_SCHEMA.to_string(),
        decision: input.decision,
        kind: EntityTransitionKind::DeniedPreserve,
        request_ref: input.refs.request_ref.clone(),
        operation_ref: input.refs.operation_ref.clone(),
        after_state_ref: input.refs.before_state_ref.clone(),
        before_state_ref: input.refs.before_state_ref.clone(),
        next_state: input.state.clone(),
        effects: Vec::new(),
        restored_classes: Vec::new(),
        issue: Some(input.issue),
        effects_require_fresh_admission: true,
        external_effect_retry_authorized: false,
        receipt_authority: false,
    }
}
