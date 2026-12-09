#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
fn step(state: &super::LifecycleState, kind: super::LifecycleEventKind, expectation: &str) -> super::LifecycleState {
    super::plan_lifecycle_transition(
        state,
        &super::LifecycleEvent::simple(kind, state.generation, state.incarnation),
        super::ResourceUsage::default(),
        4,
    )
    .expect(expectation)
}

#[test]
fn drained_members_can_checkpoint_before_generation_replacement() {
    let running = super::LifecycleState {
        generation: super::Generation::new(4),
        incarnation: super::Incarnation::new(9),
        phase: super::LifecyclePhase::Running,
        restart_attempts: 1,
        health: super::HealthState::Healthy,
        checkpoint_ref: None,
    };
    let usage = super::ResourceUsage::default();
    let drain = step(&running, super::LifecycleEventKind::BeginDrain, "running member begins draining");
    let drained = step(&drain, super::LifecycleEventKind::DrainSucceeded, "idle member drains");
    let checkpointing = step(
        &drained,
        super::LifecycleEventKind::BeginCheckpoint,
        "drained member must be checkpointable without accepting more work",
    );
    let checkpoint_ref = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string();
    let completed = super::plan_lifecycle_transition(
        &checkpointing,
        &super::LifecycleEvent {
            kind: super::LifecycleEventKind::CheckpointSucceeded,
            generation: checkpointing.generation,
            incarnation: checkpointing.incarnation,
            next_generation: None,
            checkpoint_ref: Some(checkpoint_ref.clone()),
            failure_class: None,
        },
        usage,
        4,
    )
    .expect("checkpoint records its immutable state reference");
    assert_eq!(completed.checkpoint_ref.as_deref(), Some(checkpoint_ref.as_str()));
    let old_work = super::WorkPresentation {
        work_ref: checkpoint_ref,
        class: super::WorkClass::RuntimeLocal,
        generation: running.generation,
        incarnation: running.incarnation,
    };
    let upgraded = super::plan_lifecycle_transition(
        &completed,
        &super::LifecycleEvent {
            kind: super::LifecycleEventKind::BeginUpgrade,
            generation: completed.generation,
            incarnation: completed.incarnation,
            next_generation: completed.generation.checked_add(1),
            checkpoint_ref: None,
            failure_class: None,
        },
        usage,
        4,
    )
    .expect("checkpoint permits admitted generation replacement");
    let issues = super::admit_work_delivery(&upgraded, &old_work, None).expect_err("pre-upgrade work is stale");
    assert!(issues.iter().any(|issue| matches!(issue, super::ReadmissionIssue::StaleGeneration { .. })));
}
