use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const REQUIRED_SELECTED_CONCEPT_COUNT: usize = 5;
const MAX_RESTORE_ISSUES_PER_CLASS: usize = 2;
const REQUIRED_SELECTED_CONCEPTS: [&str; REQUIRED_SELECTED_CONCEPT_COUNT] = [
    "keyed-addressability",
    "generation-fenced-runtime",
    "sleep-intent-and-rewake-separation",
    "persisted-state-and-scheduled-events",
    "runtime-and-durable-survival-separation",
];

// r[impl molten.addressable_actor.profile]
pub fn validate_entity_key(key: &EntityKey) -> Vec<EntityError> {
    let mut issues = Vec::new();
    if key.schema != ACTOR_KEY_SCHEMA {
        issues.push(EntityError::SchemaMismatch);
    }
    let has_valid_scope =
        crate::fabric::valid_blake3_ref(&key.namespace_ref) && crate::fabric::valid_fabric_token(&key.actor_type);
    let has_valid_key = !key.key.is_empty()
        && key.key.len() <= MAX_ACTOR_KEY_BYTES
        && key
            .key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/'));
    if !has_valid_scope || !has_valid_key {
        issues.push(EntityError::MalformedActorKey);
    }
    issues
}

// r[impl molten.addressable_actor.profile]
// r[impl molten.addressable_actor.survival]
pub fn validate_entity_profile(profile: &EntitySpec) -> Vec<EntityError> {
    let mut issues = Vec::new();
    if profile.schema != ACTOR_PROFILE_SCHEMA {
        issues.push(EntityError::SchemaMismatch);
    }
    if profile.profile_version != ADDRESSABLE_ACTOR_PROFILE_VERSION {
        issues.push(EntityError::UnsupportedProfileVersion);
    }
    if !crate::fabric::valid_fabric_token(&profile.profile_id) {
        issues.push(EntityError::MalformedActorKey);
    }
    let is_source_matched = profile.reference_source.repository == RIVET_ACTORS_REPOSITORY
        && profile.reference_source.revision == RIVET_ACTORS_REVISION
        && profile.reference_source.license == RIVET_ACTORS_LICENSE;
    let is_concepts_matched =
        profile.reference_source.selected_concepts.iter().map(String::as_str).eq(REQUIRED_SELECTED_CONCEPTS);
    if !is_source_matched || !is_concepts_matched {
        issues.push(EntityError::ReferenceSourceMismatch);
    }
    let references = [
        &profile.system_extension_profile_ref,
        &profile.placement_profile_ref,
        &profile.delivery_profile_ref,
        &profile.durable_state_profile_ref,
        &profile.time_profile_ref,
        &profile.resource_profile_ref,
        &profile.supervision_profile_ref,
        &profile.authority_profile_ref,
        &profile.evidence_profile_ref,
    ];
    if references.iter().any(|reference| !crate::fabric::valid_blake3_ref(reference)) {
        issues.push(EntityError::MalformedReference);
    }
    if profile.idle_after_ticks == 0 {
        issues.push(EntityError::InvalidIdlePolicy);
    }
    if profile.maximum_drain_items == 0 {
        issues.push(EntityError::InvalidDrainPolicy);
    }
    issues.extend(validate_survival_matrix(&profile.survival));
    if profile.non_claims != required_entity_non_claims() {
        issues.push(EntityError::MissingNonClaim);
    }
    debug_assert!(!issues.is_empty() || profile.schema == ACTOR_PROFILE_SCHEMA);
    debug_assert!(!issues.is_empty() || (profile.idle_after_ticks > 0 && profile.maximum_drain_items > 0));
    issues
}

pub fn validate_entity_state(state: &EntityLedger) -> Vec<EntityError> {
    let mut issues = Vec::new();
    if state.schema != ACTOR_STATE_SCHEMA {
        issues.push(EntityError::SchemaMismatch);
    }
    let required_refs = [
        &state.actor_key_ref,
        &state.profile_ref,
        &state.system_extension_manifest_ref,
        &state.placement_ref,
    ];
    let optional_refs = [
        state.checkpoint_ref.as_deref(),
        state.durable_state_ref.as_deref(),
        state.active_wake_ref.as_deref(),
        state.unknown_effect_ref.as_deref(),
    ];
    let has_invalid_required = required_refs.iter().any(|reference| !crate::fabric::valid_blake3_ref(reference));
    let has_invalid_optional =
        optional_refs.into_iter().flatten().any(|reference| !crate::fabric::valid_blake3_ref(reference));
    if has_invalid_required || has_invalid_optional {
        issues.push(EntityError::MalformedReference);
    }
    if state.extension_generation < ADDRESSABLE_ACTOR_INITIAL_GENERATION {
        issues.push(EntityError::StaleGeneration);
    }
    if state.applied_operations.len() > MAX_ACTOR_OPERATIONS {
        issues.push(EntityError::OperationCapacityExceeded);
    }
    if state.completed_event_refs.len() > MAX_ACTOR_COMPLETED_EVENTS {
        issues.push(EntityError::CompletedEventCapacityExceeded);
    }
    if !sorted_unique_refs(&state.completed_event_refs)
        || state.applied_operations.values().any(|operation| {
            !crate::fabric::valid_blake3_ref(&operation.request_ref)
                || !crate::fabric::valid_blake3_ref(&operation.operation_ref)
        })
    {
        issues.push(EntityError::StateIdentityMismatch);
    }
    debug_assert!(!issues.is_empty() || state.schema == ACTOR_STATE_SCHEMA);
    debug_assert!(!issues.is_empty() || state.applied_operations.len() <= MAX_ACTOR_OPERATIONS);
    issues
}

pub fn validate_entity_request(request: &EntityCall) -> Vec<EntityError> {
    let mut issues = Vec::new();
    if request.schema != ACTOR_REQUEST_SCHEMA {
        issues.push(EntityError::SchemaMismatch);
    }
    if request.operation_id.is_empty()
        || request.operation_id.len() > MAX_ACTOR_OPERATION_ID_BYTES
        || !request
            .operation_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        issues.push(EntityError::MalformedOperationId);
    }
    let references = [
        &request.actor_key_ref,
        &request.placement_ref,
        &request.admission.profile_ref,
        &request.admission.system_extension_manifest_ref,
        &request.admission.authority_ref,
        &request.admission.resource_ref,
        &request.admission.adapter_ref,
    ];
    if references.iter().any(|reference| !crate::fabric::valid_blake3_ref(reference))
        || operation_refs(&request.operation)
            .iter()
            .any(|reference| !crate::fabric::valid_blake3_ref(reference))
    {
        issues.push(EntityError::MalformedReference);
    }
    debug_assert!(!issues.is_empty() || request.schema == ACTOR_REQUEST_SCHEMA);
    debug_assert!(!issues.is_empty() || !request.operation_id.is_empty());
    issues
}

// r[impl molten.addressable_actor.survival]
pub fn validate_restore_classes(matrix: &EntitySurvivalMatrix, classes: &[SurvivalClass]) -> Vec<EntityError> {
    let issue_slots = classes.len().saturating_mul(MAX_RESTORE_ISSUES_PER_CLASS);
    let mut issues = Vec::with_capacity(issue_slots);
    let mut seen = alloc::collections::BTreeSet::new();
    for class in classes {
        if !seen.insert(*class) {
            issues.push(EntityError::DuplicateRestoreClass { class: *class });
        }
        if !matrix.disposition(*class).is_some_and(SurvivalDisposition::permits_restore) {
            issues.push(EntityError::RestoreClassDenied { class: *class });
        }
    }
    issues
}

// r[impl molten.addressable_actor.lifecycle]
pub fn validate_system_extension_binding(
    actor: &EntityLedger,
    extension: &crate::system_extension::LifecycleState,
) -> Vec<EntityError> {
    let mut issues = Vec::new();
    if actor.extension_generation != extension.generation.get() {
        issues.push(EntityError::SystemExtensionGenerationMismatch);
    }
    if !entity_phase_matches_system_extension(actor.phase, extension.phase) {
        issues.push(EntityError::SystemExtensionPhaseMismatch);
    }
    if actor.checkpoint_ref != extension.checkpoint_ref {
        issues.push(EntityError::SystemExtensionCheckpointMismatch);
    }
    issues
}

#[must_use]
pub const fn entity_phase_matches_system_extension(
    actor: EntityPhase,
    extension: crate::system_extension::LifecyclePhase,
) -> bool {
    match actor {
        EntityPhase::Dormant => matches!(extension, crate::system_extension::LifecyclePhase::Drained),
        EntityPhase::Starting => matches!(
            extension,
            crate::system_extension::LifecyclePhase::Starting | crate::system_extension::LifecyclePhase::Initializing
        ),
        EntityPhase::Running => matches!(extension, crate::system_extension::LifecyclePhase::Running),
        EntityPhase::Draining => matches!(extension, crate::system_extension::LifecyclePhase::Draining),
        EntityPhase::Stopped => matches!(extension, crate::system_extension::LifecyclePhase::Stopped),
        EntityPhase::Degraded => matches!(
            extension,
            crate::system_extension::LifecyclePhase::Failed | crate::system_extension::LifecyclePhase::Quarantined
        ),
        EntityPhase::Recovering => matches!(
            extension,
            crate::system_extension::LifecyclePhase::Recovering | crate::system_extension::LifecyclePhase::Restarting
        ),
    }
}

fn validate_survival_matrix(matrix: &EntitySurvivalMatrix) -> Vec<EntityError> {
    let mut issues = Vec::with_capacity(MAX_RESTORE_ISSUES_PER_CLASS);
    if matrix.schema != ACTOR_SURVIVAL_MATRIX_SCHEMA
        || matrix.profile_version != ADDRESSABLE_ACTOR_PROFILE_VERSION
        || matrix != &standard_entity_survival_matrix()
    {
        issues.push(EntityError::SurvivalMatrixMismatch);
    }
    let mut seen = alloc::collections::BTreeSet::new();
    for rule in &matrix.rules {
        if !seen.insert(rule.class) {
            issues.push(EntityError::DuplicateSurvivalClass);
            break;
        }
    }
    issues
}

fn sorted_unique_refs(values: &[String]) -> bool {
    values.windows(2).all(|window| window[0] < window[1])
        && values.iter().all(|reference| crate::fabric::valid_blake3_ref(reference))
}

fn operation_refs(operation: &EntityOperation) -> Vec<&str> {
    match operation {
        EntityOperation::Wake { reason } => match reason {
            WakeReason::Message {
                delivery_item_ref,
                delivery_token_ref,
            } => vec![delivery_item_ref, delivery_token_ref],
            WakeReason::Timer { timer_ref } => vec![timer_ref],
            WakeReason::Connection { connection_ref } => vec![connection_ref],
            WakeReason::Operator { operator_request_ref } => vec![operator_request_ref],
        },
        EntityOperation::StartSucceeded { wake_ref } => vec![wake_ref],
        EntityOperation::IdleSleep { checkpoint_ref, .. }
        | EntityOperation::DrainSucceeded { checkpoint_ref, .. }
        | EntityOperation::BeginRecovery { checkpoint_ref } => vec![checkpoint_ref],
        EntityOperation::BeginDrain | EntityOperation::Stop => Vec::new(),
        EntityOperation::Degrade { failure_ref } | EntityOperation::RecoveryFailed { failure_ref } => {
            vec![failure_ref]
        }
        EntityOperation::RecoverySucceeded {
            checkpoint_ref,
            durable_state_ref,
            ..
        } => vec![checkpoint_ref, durable_state_ref],
        EntityOperation::CompleteDelivery {
            delivery_item_ref,
            delivery_token_ref,
            semantic_event_ref,
            semantic_commit_ref,
        } => vec![
            delivery_item_ref,
            delivery_token_ref,
            semantic_event_ref,
            semantic_commit_ref,
        ],
        EntityOperation::RecordUnknownEffect { effect_ref } => vec![effect_ref],
        EntityOperation::ResolveUnknownEffect {
            effect_ref,
            resolution_ref,
            checkpoint_ref,
        } => vec![effect_ref, resolution_ref, checkpoint_ref],
    }
}
