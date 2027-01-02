#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
const GENERATION_INCREMENT: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LifecyclePhase {
    Absent,
    Installed,
    Admitted,
    Initializing,
    Initialized,
    Starting,
    Running,
    Checkpointing,
    Recovering,
    Draining,
    Drained,
    Failed,
    Restarting,
    Upgrading,
    RollingBack,
    ShuttingDown,
    Quarantined,
    Stopped,
    Removed,
}

impl LifecyclePhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Installed => "installed",
            Self::Admitted => "admitted",
            Self::Initializing => "initializing",
            Self::Initialized => "initialized",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Checkpointing => "checkpointing",
            Self::Recovering => "recovering",
            Self::Draining => "draining",
            Self::Drained => "drained",
            Self::Failed => "failed",
            Self::Restarting => "restarting",
            Self::Upgrading => "upgrading",
            Self::RollingBack => "rolling-back",
            Self::ShuttingDown => "shutting-down",
            Self::Quarantined => "quarantined",
            Self::Stopped => "stopped",
            Self::Removed => "removed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleState {
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
    pub phase: LifecyclePhase,
    pub restart_attempts: u64,
    pub health: super::HealthState,
    pub checkpoint_ref: Option<String>,
}

impl LifecycleState {
    pub const fn absent() -> Self {
        Self {
            generation: super::Generation::new(0),
            incarnation: super::Incarnation::new(0),
            phase: LifecyclePhase::Absent,
            restart_attempts: 0,
            health: super::HealthState::Unknown,
            checkpoint_ref: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LifecycleEventKind {
    Install,
    Admit,
    BeginInitialize,
    InitializeSucceeded,
    BeginStart,
    StartSucceeded,
    BeginCheckpoint,
    CheckpointSucceeded,
    CheckpointFailed,
    BeginRecovery,
    RecoverySucceeded,
    RecoveryFailed,
    BeginDrain,
    DrainSucceeded,
    Failure,
    BeginRestart,
    BeginUpgrade,
    UpgradeSucceeded,
    UpgradeFailed,
    BeginRollback,
    RollbackSucceeded,
    RollbackFailed,
    BeginShutdown,
    ShutdownSucceeded,
    Remove,
}

impl LifecycleEventKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Admit => "admit",
            Self::BeginInitialize => "begin-initialize",
            Self::InitializeSucceeded => "initialize-succeeded",
            Self::BeginStart => "begin-start",
            Self::StartSucceeded => "start-succeeded",
            Self::BeginCheckpoint => "begin-checkpoint",
            Self::CheckpointSucceeded => "checkpoint-succeeded",
            Self::CheckpointFailed => "checkpoint-failed",
            Self::BeginRecovery => "begin-recovery",
            Self::RecoverySucceeded => "recovery-succeeded",
            Self::RecoveryFailed => "recovery-failed",
            Self::BeginDrain => "begin-drain",
            Self::DrainSucceeded => "drain-succeeded",
            Self::Failure => "failure",
            Self::BeginRestart => "begin-restart",
            Self::BeginUpgrade => "begin-upgrade",
            Self::UpgradeSucceeded => "upgrade-succeeded",
            Self::UpgradeFailed => "upgrade-failed",
            Self::BeginRollback => "begin-rollback",
            Self::RollbackSucceeded => "rollback-succeeded",
            Self::RollbackFailed => "rollback-failed",
            Self::BeginShutdown => "begin-shutdown",
            Self::ShutdownSucceeded => "shutdown-succeeded",
            Self::Remove => "remove",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleEvent {
    pub kind: LifecycleEventKind,
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
    pub next_generation: Option<super::Generation>,
    pub checkpoint_ref: Option<String>,
    pub failure_class: Option<super::FailureClass>,
}

impl LifecycleEvent {
    pub const fn simple(
        kind: LifecycleEventKind,
        generation: super::Generation,
        incarnation: super::Incarnation,
    ) -> Self {
        Self {
            kind,
            generation,
            incarnation,
            next_generation: None,
            checkpoint_ref: None,
            failure_class: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifecycleIssue {
    StaleGeneration {
        actual: u64,
        active: u64,
    },
    StaleIncarnation {
        actual: u64,
        active: u64,
    },
    IncarnationOverflow,
    InitialGenerationMismatch {
        actual: super::Generation,
        expected: super::Generation,
    },
    MissingNextGeneration,
    UnexpectedNextGeneration(super::Generation),
    GenerationOverflow,
    NonSequentialGeneration {
        actual: super::Generation,
        expected: super::Generation,
    },
    IllegalTransition {
        phase: LifecyclePhase,
        event: LifecycleEventKind,
    },
    MissingFailureClass,
    UnexpectedFailureClass(super::FailureClass),
    MissingCheckpointRef,
    MalformedCheckpointRef(String),
    UnexpectedCheckpointRef(String),
    RestartBudgetExhausted,
    ResourcesNotDrained(super::ResourceUsage),
}

/// Checks the generation, incarnation, failure class, and checkpoint reference an event carries.
pub(crate) fn validate_event_shape(
    state: &super::LifecycleState,
    event: &super::LifecycleEvent,
) -> Vec<super::LifecycleIssue> {
    let mut issues = Vec::new();
    if event.kind == super::LifecycleEventKind::Install {
        if event.generation != super::INITIAL_SYSTEM_EXTENSION_GENERATION {
            issues.push(super::LifecycleIssue::InitialGenerationMismatch {
                actual: event.generation,
                expected: super::INITIAL_SYSTEM_EXTENSION_GENERATION,
            });
        }
    } else if event.generation != state.generation {
        issues.push(super::LifecycleIssue::StaleGeneration {
            actual: event.generation.get(),
            active: state.generation.get(),
        });
    }
    if event.incarnation != state.incarnation {
        issues.push(super::LifecycleIssue::StaleIncarnation {
            actual: event.incarnation.get(),
            active: state.incarnation.get(),
        });
    }
    let needs_next_generation =
        matches!(event.kind, super::LifecycleEventKind::BeginUpgrade | super::LifecycleEventKind::BeginRollback);
    if needs_next_generation {
        match event.next_generation {
            None => issues.push(super::LifecycleIssue::MissingNextGeneration),
            Some(actual) => match state.generation.checked_add(GENERATION_INCREMENT) {
                None => issues.push(super::LifecycleIssue::GenerationOverflow),
                Some(expected) if actual != expected => {
                    issues.push(super::LifecycleIssue::NonSequentialGeneration { actual, expected });
                }
                Some(_) => {}
            },
        }
    } else if let Some(generation) = event.next_generation {
        issues.push(super::LifecycleIssue::UnexpectedNextGeneration(generation));
    }
    let needs_failure_class = matches!(
        event.kind,
        super::LifecycleEventKind::Failure
            | super::LifecycleEventKind::CheckpointFailed
            | super::LifecycleEventKind::RecoveryFailed
            | super::LifecycleEventKind::UpgradeFailed
            | super::LifecycleEventKind::RollbackFailed
    );
    match (needs_failure_class, event.failure_class) {
        (true, None) => issues.push(super::LifecycleIssue::MissingFailureClass),
        (false, Some(failure)) => issues.push(super::LifecycleIssue::UnexpectedFailureClass(failure)),
        _ => {}
    }
    let needs_checkpoint_ref = matches!(
        event.kind,
        super::LifecycleEventKind::CheckpointSucceeded | super::LifecycleEventKind::RecoverySucceeded
    );
    match (needs_checkpoint_ref, event.checkpoint_ref.as_ref()) {
        (true, None) => issues.push(super::LifecycleIssue::MissingCheckpointRef),
        (_, Some(reference)) if !super::valid_ref(reference) => {
            issues.push(super::LifecycleIssue::MalformedCheckpointRef(reference.clone()));
        }
        (false, Some(reference)) => issues.push(super::LifecycleIssue::UnexpectedCheckpointRef(reference.clone())),
        _ => {}
    }
    debug_assert!(!needs_failure_class || event.failure_class.is_some() || !issues.is_empty());
    debug_assert!(!needs_checkpoint_ref || event.checkpoint_ref.is_some() || !issues.is_empty());
    issues
}
