use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestRestoreClass {
    NotStarted,
    RunningObserved,
    Terminal,
    Unknown,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestRestoreInventory {
    pub operation_ref: String,
    pub kind: GuestOperationKind,
    pub class: GuestRestoreClass,
    pub is_retry_permitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestRemovalPlan {
    pub instance_id: String,
    pub generation: super::super::Generation,
}

// r[impl molten.system_extension.native_host.recovery]
pub fn admit_guest_instance_restore(
    profile: &AdmittedGuestDaemonProfile,
    executable: &AdmittedGuestExecutable,
    instance: &GuestInstanceRecord,
) -> Result<(), Vec<GuestDaemonIssue>> {
    let mut issues = Vec::with_capacity(8);
    if instance.schema != NATIVE_INSTANCE_STATE_SCHEMA {
        issues.push(GuestDaemonIssue::SchemaMismatch {
            field: "instance-schema",
            actual: instance.schema.clone(),
            expected: NATIVE_INSTANCE_STATE_SCHEMA,
        });
    }
    for (field, is_matching) in [
        ("profile-ref", instance.profile_ref == profile.profile.profile_ref),
        ("executable-ref", instance.executable_ref == executable.executable.executable_ref),
        ("manifest-ref", instance.manifest_ref == executable.executable.manifest_ref),
        ("state-schema-ref", instance.state_schema_ref == executable.executable.state_schema_ref),
        (
            "checkpoint-ref",
            !matches!(
                instance.lifecycle.phase,
                super::super::LifecyclePhase::Running
                    | super::super::LifecyclePhase::Failed
                    | super::super::LifecyclePhase::Restarting
            ) || instance.checkpoint_ref.is_some(),
        ),
        (
            "state-ref",
            instance.lifecycle.phase != super::super::LifecyclePhase::Running || instance.state_ref.is_some(),
        ),
    ] {
        if !is_matching {
            issues.push(GuestDaemonIssue::IdentityMismatch(field));
        }
    }
    if instance.lifecycle.generation == super::super::Generation::new(0) {
        issues.push(GuestDaemonIssue::StaleGeneration { actual: 0, active: 1 });
    }
    if instance.unresolved.len() > profile.profile.max_unresolved_operations {
        issues.push(GuestDaemonIssue::TooManyUnresolvedOperations {
            actual: instance.unresolved.len(),
            maximum: profile.profile.max_unresolved_operations,
        });
    }
    debug_assert!(instance.schema == NATIVE_INSTANCE_STATE_SCHEMA || !issues.is_empty());
    debug_assert!(instance.unresolved.len() <= profile.profile.max_unresolved_operations || !issues.is_empty());
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

// r[impl molten.system_extension.native_host.intent]
// r[impl molten.system_extension.native_host.value_intent]
pub fn commit_guest_operation_intent(
    profile: &AdmittedGuestDaemonProfile,
    instance: &GuestInstanceRecord,
    operation: GuestOperationRecord,
) -> Result<GuestInstanceRecord, Vec<GuestDaemonIssue>> {
    let mut issues = Vec::with_capacity(4);
    if operation.schema != NATIVE_OPERATION_SCHEMA {
        issues.push(GuestDaemonIssue::SchemaMismatch {
            field: "operation-schema",
            actual: operation.schema.clone(),
            expected: NATIVE_OPERATION_SCHEMA,
        });
    }
    if operation.generation != instance.lifecycle.generation {
        issues.push(GuestDaemonIssue::StaleGeneration {
            actual: operation.generation.get(),
            active: instance.lifecycle.generation.get(),
        });
    }
    if operation.state != GuestOperationState::IntentCommitted || operation.is_retry_permitted {
        issues.push(GuestDaemonIssue::InvalidOperationTransition {
            previous: operation.state,
            next: GuestOperationState::IntentCommitted,
        });
    }
    if instance.unresolved.iter().any(|pending| pending.operation_ref == operation.operation_ref)
        || instance.completed_operation_refs.contains(&operation.operation_ref)
    {
        issues.push(GuestDaemonIssue::DuplicateOperation(operation.operation_ref.clone()));
    }
    let Some(next_count) = instance.unresolved.len().checked_add(1) else {
        issues.push(GuestDaemonIssue::OperationCountOverflow);
        return Err(issues);
    };
    if next_count > profile.profile.max_unresolved_operations {
        issues.push(GuestDaemonIssue::TooManyUnresolvedOperations {
            actual: next_count,
            maximum: profile.profile.max_unresolved_operations,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut next = instance.clone();
    next.unresolved.push(operation);
    next.unresolved.sort_by(|left, right| left.operation_ref.cmp(&right.operation_ref));
    debug_assert_eq!(next.unresolved.len(), next_count);
    debug_assert!(next.unresolved.len() <= profile.profile.max_unresolved_operations);
    Ok(next)
}

// r[impl molten.system_extension.native_host.recovery]
pub fn observe_guest_operation(
    instance: &GuestInstanceRecord,
    operation_ref: &str,
    next_state: GuestOperationState,
    terminal_ref: Option<String>,
) -> Result<GuestInstanceRecord, Vec<GuestDaemonIssue>> {
    let Some(index) = instance.unresolved.iter().position(|operation| operation.operation_ref == operation_ref) else {
        return Err(vec![GuestDaemonIssue::OperationNotFound(operation_ref.to_string())]);
    };
    let operation = &instance.unresolved[index];
    if !valid_operation_transition(operation.state, next_state, terminal_ref.as_deref()) {
        return Err(vec![GuestDaemonIssue::InvalidOperationTransition {
            previous: operation.state,
            next: next_state,
        }]);
    }
    let mut next = instance.clone();
    if next_state == GuestOperationState::Terminal {
        let mut completed = next.unresolved.remove(index);
        completed.state = GuestOperationState::Terminal;
        completed.terminal_ref = terminal_ref;
        next.completed_operations.push(completed);
        next.completed_operations.sort_by(|left, right| left.operation_ref.cmp(&right.operation_ref));
    } else {
        next.unresolved[index].state = next_state;
        next.unresolved[index].terminal_ref = terminal_ref;
    }
    debug_assert!(next.completed_operations.len() >= instance.completed_operations.len());
    debug_assert!(next.unresolved.len() <= instance.unresolved.len());
    Ok(next)
}

// r[impl molten.system_extension.native_host.effect_completion]
pub fn admit_guest_effect_completion(
    instance: &GuestInstanceRecord,
    input: &GuestEffectCompletionInput,
) -> Result<GuestCompletionCallbackPlan, Vec<GuestDaemonIssue>> {
    if instance.completed_operation_refs.contains(&input.operation_ref) {
        return Err(vec![GuestDaemonIssue::CompletionAlreadyConsumed(input.operation_ref.clone())]);
    }
    let Some(operation) = instance
        .unresolved
        .iter()
        .chain(&instance.completed_operations)
        .find(|op| op.operation_ref == input.operation_ref)
    else {
        return Err(vec![GuestDaemonIssue::OperationNotFound(input.operation_ref.clone())]);
    };
    let mut issues = Vec::with_capacity(4);
    if operation.kind != GuestOperationKind::Effect {
        issues.push(GuestDaemonIssue::OperationKindMismatch);
    }
    if operation.parent_ref != input.effect_ref {
        issues.push(GuestDaemonIssue::IdentityMismatch("effect-ref"));
    }
    if input.generation != instance.lifecycle.generation || operation.generation != input.generation {
        issues.push(GuestDaemonIssue::StaleGeneration {
            actual: input.generation.get(),
            active: instance.lifecycle.generation.get(),
        });
    }
    for (field, v) in [
        ("completion-ref", &input.completion_ref),
        ("port-binding-ref", &input.port_binding_ref),
    ] {
        if !super::super::valid_ref(v) {
            issues.push(GuestDaemonIssue::MalformedRef {
                field,
                value: v.clone(),
            });
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(operation.kind, GuestOperationKind::Effect);
    debug_assert_eq!(input.generation, instance.lifecycle.generation);
    Ok(GuestCompletionCallbackPlan {
        completion_ref: input.completion_ref.clone(),
        payload_ref: input.completion_ref.clone(),
        generation: input.generation,
    })
}

pub fn consume_guest_effect_completion(
    instance: &GuestInstanceRecord,
    input: &GuestEffectCompletionInput,
) -> Result<GuestInstanceRecord, Vec<GuestDaemonIssue>> {
    admit_guest_effect_completion(instance, input)?;
    let mut next = instance.clone();
    next.completed_operation_refs.push(input.operation_ref.clone());
    next.completed_operation_refs.sort();
    next.completed_operation_refs.dedup();
    Ok(next)
}

// r[impl molten.system_extension.native_host.recovery]
pub fn classify_guest_restore(instance: &GuestInstanceRecord) -> Vec<GuestRestoreInventory> {
    let mut inventory = instance
        .unresolved
        .iter()
        .map(|operation| GuestRestoreInventory {
            operation_ref: operation.operation_ref.clone(),
            kind: operation.kind,
            class: match (operation.generation == instance.lifecycle.generation, operation.state) {
                (false, _) | (_, GuestOperationState::Stale) => GuestRestoreClass::Stale,
                (true, GuestOperationState::IntentCommitted) => GuestRestoreClass::NotStarted,
                (true, GuestOperationState::Started) => GuestRestoreClass::RunningObserved,
                (true, GuestOperationState::Terminal) => GuestRestoreClass::Terminal,
                (true, GuestOperationState::Unknown) => GuestRestoreClass::Unknown,
            },
            is_retry_permitted: false,
        })
        .collect::<Vec<_>>();
    inventory.sort_by(|left, right| left.operation_ref.cmp(&right.operation_ref));
    debug_assert_eq!(inventory.len(), instance.unresolved.len());
    debug_assert!(inventory.iter().all(|row| !row.is_retry_permitted));
    inventory
}

// r[impl molten.system_extension.native_host.operator]
pub fn admit_guest_removal(instance: &GuestInstanceRecord) -> Result<GuestRemovalPlan, Vec<GuestDaemonIssue>> {
    let mut blockers = instance.unresolved.iter().map(|operation| operation.operation_ref.clone()).collect::<Vec<_>>();
    if instance.is_accepting_ingress {
        blockers.push("active-ingress".to_string());
    }
    if !instance.usage.is_idle() {
        blockers.push("active-resource-usage".to_string());
    }
    if !matches!(
        instance.lifecycle.phase,
        super::super::LifecyclePhase::Stopped | super::super::LifecyclePhase::Removed
    ) {
        blockers.push("missing-terminal-lifecycle".to_string());
    }
    blockers.sort();
    if !blockers.is_empty() {
        return Err(vec![GuestDaemonIssue::RemovalBlocked(blockers)]);
    }
    debug_assert!(instance.unresolved.is_empty());
    debug_assert!(!instance.is_accepting_ingress && instance.usage.is_idle());
    Ok(GuestRemovalPlan {
        instance_id: instance.instance_id.clone(),
        generation: instance.lifecycle.generation,
    })
}

fn valid_operation_transition(
    previous: GuestOperationState,
    next: GuestOperationState,
    terminal_ref: Option<&str>,
) -> bool {
    match (previous, next) {
        (GuestOperationState::IntentCommitted, GuestOperationState::Started)
        | (
            GuestOperationState::IntentCommitted | GuestOperationState::Started,
            GuestOperationState::Unknown | GuestOperationState::Stale,
        ) => terminal_ref.is_none(),
        (
            GuestOperationState::IntentCommitted | GuestOperationState::Started | GuestOperationState::Unknown,
            GuestOperationState::Terminal,
        ) => terminal_ref.is_some_and(super::super::valid_ref),
        _ => false,
    }
}
