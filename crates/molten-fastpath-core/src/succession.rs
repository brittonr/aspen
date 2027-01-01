//! View-change recovery: pause, agree a recovery set, commit its marker, then resume.

use alloc::borrow::ToOwned;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RecoveryPhase {
    Normal,
    Paused,
    Agreed,
    MarkerCommitted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryState {
    pub acceleration_view: u64,
    pub base_view: u64,
    pub last_normal_view: u64,
    pub phase: RecoveryPhase,
    pub accepted_commands: alloc::collections::BTreeSet<alloc::string::String>,
    pub recovery_set: alloc::collections::BTreeSet<alloc::string::String>,
    pub marker_ref: Option<alloc::string::String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RecoveryAction {
    BeginViewChange {
        new_base_view: u64,
    },
    AgreeRecoverySet {
        commands: alloc::collections::BTreeSet<alloc::string::String>,
    },
    CommitRecoveryMarker {
        marker_ref: alloc::string::String,
    },
    ResumeNormalView {
        new_acceleration_view: u64,
    },
}

/// A refused recovery transition. The variants after `ViewMismatch` come from the ordered recovery
/// planner and gate in [`crate::acceleration::recover`], which drive this phase machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RecoveryIssue {
    EmptyMarker,
    NewViewNotAhead,
    RecoverySetDropsAcceptedCommand,
    RecoverySetNotAgreed,
    RecoveryNotPaused,
    ResumeBeforeMarker,
    ViewMismatch,
    /// The quorums leave `2 * RecoveryThreshold <= QuorumSize`, so two orders could both be
    /// supported.
    AmbiguousRecoveryThreshold,
    DuplicateRecoveryReport,
    /// A fast commit was recorded while recovery was pausing normal work.
    FastCommitOutsideNormalView,
    InsufficientRecoveryReports,
    /// The marker was offered before the base engine committed every recovered command.
    MarkerBeforeRecoveredWork,
    /// The marker does not seal exactly the agreed view and recovered length.
    MarkerMismatch,
    /// The base engine committed a command outside the agreed recovery before the view resumed.
    NewViewWorkBeforeResume,
    /// The base engine committed a recovered command ahead of its agreed position.
    RecoveredOutOfOrder,
    /// A further command is supported, so the agreed order stops short of the maximal extension.
    RecoveryIncomplete,
    /// A position of the agreed order lacks `RecoveryThreshold` supporting reports.
    RecoveryOrderUnsupported,
    UnknownRecoveryReporter,
}

impl core::fmt::Display for RecoveryIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(match self {
            Self::EmptyMarker => "empty-marker",
            Self::NewViewNotAhead => "new-view-not-ahead",
            Self::RecoverySetDropsAcceptedCommand => "recovery-set-drops-accepted-command",
            Self::RecoverySetNotAgreed => "recovery-set-not-agreed",
            Self::RecoveryNotPaused => "recovery-not-paused",
            Self::ResumeBeforeMarker => "resume-before-marker",
            Self::ViewMismatch => "view-mismatch",
            Self::AmbiguousRecoveryThreshold => "ambiguous-recovery-threshold",
            Self::DuplicateRecoveryReport => "duplicate-recovery-report",
            Self::FastCommitOutsideNormalView => "fast-commit-outside-normal-view",
            Self::InsufficientRecoveryReports => "insufficient-recovery-reports",
            Self::MarkerBeforeRecoveredWork => "marker-before-recovered-work",
            Self::MarkerMismatch => "marker-mismatch",
            Self::NewViewWorkBeforeResume => "new-view-work-before-resume",
            Self::RecoveredOutOfOrder => "recovered-out-of-order",
            Self::RecoveryIncomplete => "recovery-incomplete",
            Self::RecoveryOrderUnsupported => "recovery-order-unsupported",
            Self::UnknownRecoveryReporter => "unknown-recovery-reporter",
        })
    }
}

impl core::error::Error for RecoveryIssue {}

// r[impl molten.consensus.fast_path_model.view_change_recovery]
pub fn transition_recovery(state: &RecoveryState, action: &RecoveryAction) -> Result<RecoveryState, RecoveryIssue> {
    match action {
        RecoveryAction::BeginViewChange { new_base_view } => begin_view_change(state, *new_base_view),
        RecoveryAction::AgreeRecoverySet { commands } => agree_recovery_set(state, commands),
        RecoveryAction::CommitRecoveryMarker { marker_ref } => commit_marker(state, marker_ref),
        RecoveryAction::ResumeNormalView { new_acceleration_view } => resume_normal(state, *new_acceleration_view),
    }
}

fn begin_view_change(state: &RecoveryState, new_base_view: u64) -> Result<RecoveryState, RecoveryIssue> {
    if new_base_view <= state.base_view {
        return Err(RecoveryIssue::NewViewNotAhead);
    }
    let mut next = state.clone();
    if state.phase == RecoveryPhase::Normal {
        next.last_normal_view = state.acceleration_view;
        next.recovery_set.clear();
        next.marker_ref = None;
    }
    next.base_view = new_base_view;
    next.phase = RecoveryPhase::Paused;
    Ok(next)
}

fn agree_recovery_set(
    state: &RecoveryState,
    commands: &alloc::collections::BTreeSet<alloc::string::String>,
) -> Result<RecoveryState, RecoveryIssue> {
    if state.phase != RecoveryPhase::Paused {
        return Err(RecoveryIssue::RecoveryNotPaused);
    }
    if !state.accepted_commands.is_subset(commands) || !state.recovery_set.is_subset(commands) {
        return Err(RecoveryIssue::RecoverySetDropsAcceptedCommand);
    }
    let mut next = state.clone();
    next.recovery_set = commands.clone();
    next.phase = RecoveryPhase::Agreed;
    Ok(next)
}

fn commit_marker(state: &RecoveryState, marker_ref: &str) -> Result<RecoveryState, RecoveryIssue> {
    if state.phase != RecoveryPhase::Agreed {
        return Err(RecoveryIssue::RecoverySetNotAgreed);
    }
    if marker_ref.trim().is_empty() {
        return Err(RecoveryIssue::EmptyMarker);
    }
    let mut next = state.clone();
    next.marker_ref = Some(marker_ref.to_owned());
    next.phase = RecoveryPhase::MarkerCommitted;
    Ok(next)
}

fn resume_normal(state: &RecoveryState, new_acceleration_view: u64) -> Result<RecoveryState, RecoveryIssue> {
    if state.phase != RecoveryPhase::MarkerCommitted {
        return Err(RecoveryIssue::ResumeBeforeMarker);
    }
    if new_acceleration_view != state.base_view || new_acceleration_view <= state.last_normal_view {
        return Err(RecoveryIssue::ViewMismatch);
    }
    let mut next = state.clone();
    next.acceleration_view = new_acceleration_view;
    next.phase = RecoveryPhase::Normal;
    next.accepted_commands.clear();
    next.recovery_set.clear();
    next.marker_ref = None;
    Ok(next)
}
