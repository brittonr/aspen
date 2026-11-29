//! The recovery-before-new-view gate: the ordered recovery state over the succession phase machine.

type RecoveryAction = crate::succession::RecoveryAction;
type RecoveryIssue = crate::succession::RecoveryIssue;
type RecoveryPhase = crate::succession::RecoveryPhase;
type RecoveryState = crate::succession::RecoveryState;

/// The ordered recovery state over [`crate::succession::transition_recovery`]: the agreed recovery
/// order, how much of it the base engine has committed, and the marker that seals it. New-view
/// work is admitted only in a normal view; an agreed order carries forward through an
/// interrupting view change, and the next agreement must extend it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryGate {
    state: RecoveryState,
    recovered: alloc::vec::Vec<crate::quorate::OperationIdentity>,
    committed: usize,
    marker: Option<super::RecoveryMarker>,
}

impl RecoveryGate {
    /// A group in normal operation in `view`, with no recovery pending.
    pub fn new(view: u64) -> Self {
        Self {
            state: RecoveryState {
                acceleration_view: view,
                base_view: view,
                last_normal_view: view,
                phase: RecoveryPhase::Normal,
                accepted_commands: alloc::collections::BTreeSet::new(),
                recovery_set: alloc::collections::BTreeSet::new(),
                marker_ref: None,
            },
            recovered: alloc::vec::Vec::new(),
            committed: 0,
            marker: None,
        }
    }

    pub fn state(&self) -> &RecoveryState {
        &self.state
    }

    /// The agreed recovery order: the durable base log at agreement, then the recovered commands.
    pub fn recovered(&self) -> &[crate::quorate::OperationIdentity] {
        &self.recovered
    }

    /// The recovered command the base engine must commit next, while the recovery is agreed.
    pub fn next_recovery_append(&self) -> Option<&crate::quorate::OperationIdentity> {
        (self.state.phase == RecoveryPhase::Agreed).then(|| self.recovered.get(self.committed)).flatten()
    }

    /// The marker the base engine commits once every recovered command has committed.
    pub fn pending_marker(&self) -> Option<super::RecoveryMarker> {
        self.marker.filter(|_| self.state.phase == RecoveryPhase::Agreed)
    }

    /// Whether client work may enter the base engine: never between a view change and resume.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn admits_new_view_work(&self) -> bool {
        self.state.phase == RecoveryPhase::Normal
    }

    /// Record a fast commit of the normal view, which every later recovery must keep.
    pub fn record_fast_commit(&mut self, operation: &crate::quorate::OperationIdentity) -> Result<(), RecoveryIssue> {
        if self.state.phase != RecoveryPhase::Normal {
            return Err(RecoveryIssue::FastCommitOutsideNormalView);
        }
        self.state.accepted_commands.insert(operation.command_ref.clone());
        Ok(())
    }

    pub fn begin_view_change(&mut self, new_base_view: u64) -> Result<(), RecoveryIssue> {
        let is_normal = self.state.phase == RecoveryPhase::Normal;
        self.apply(&RecoveryAction::BeginViewChange { new_base_view })?;
        if is_normal {
            self.recovered.clear();
            self.committed = 0;
            self.marker = None;
        }
        Ok(())
    }

    /// Agree a plan that satisfies `AgreeRecoverySet` for `evidence` and extends any carried order.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn agree(
        &mut self,
        plan: &super::RecoveryPlan,
        evidence: super::RecoveryEvidence<'_>,
    ) -> Result<(), RecoveryIssue> {
        if self.state.phase != RecoveryPhase::Paused {
            return Err(RecoveryIssue::RecoveryNotPaused);
        }
        if plan.marker.base_view != self.state.base_view {
            return Err(RecoveryIssue::ViewMismatch);
        }
        super::verify_plan(plan, evidence)?;
        let recovered: alloc::vec::Vec<_> = evidence.base_log.iter().chain(&plan.ordered).cloned().collect();
        if !recovered.starts_with(&self.recovered) {
            return Err(RecoveryIssue::RecoverySetDropsAcceptedCommand);
        }
        let commands = recovered.iter().map(|operation| operation.command_ref.clone()).collect();
        self.apply(&RecoveryAction::AgreeRecoverySet { commands })?;
        self.committed = evidence.base_log.len();
        self.recovered = recovered;
        self.marker = Some(plan.marker);
        Ok(())
    }

    /// Track one base-engine commit: while agreed it must be the next recovered command, and after
    /// the marker nothing commits until the view resumes.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn observe_base_commit(&mut self, operation: &crate::quorate::OperationIdentity) -> Result<(), RecoveryIssue> {
        match self.state.phase {
            RecoveryPhase::Normal | RecoveryPhase::Paused => Ok(()),
            RecoveryPhase::MarkerCommitted => Err(RecoveryIssue::NewViewWorkBeforeResume),
            RecoveryPhase::Agreed => self.commit_recovered(operation),
        }
    }

    fn commit_recovered(&mut self, operation: &crate::quorate::OperationIdentity) -> Result<(), RecoveryIssue> {
        let remaining = self.recovered.get(self.committed..).unwrap_or_default();
        match remaining.iter().position(|recovered| recovered == operation) {
            Some(0) => {
                self.committed = self.committed.saturating_add(1);
                Ok(())
            }
            Some(_) => Err(RecoveryIssue::RecoveredOutOfOrder),
            None => Err(RecoveryIssue::NewViewWorkBeforeResume),
        }
    }

    pub fn commit_marker(&mut self, marker: &super::RecoveryMarker) -> Result<(), RecoveryIssue> {
        if self.state.phase != RecoveryPhase::Agreed {
            return Err(RecoveryIssue::RecoverySetNotAgreed);
        }
        if self.marker != Some(*marker) {
            return Err(RecoveryIssue::MarkerMismatch);
        }
        if self.committed != self.recovered.len() {
            return Err(RecoveryIssue::MarkerBeforeRecoveredWork);
        }
        let marker_ref = marker.reference();
        self.apply(&RecoveryAction::CommitRecoveryMarker { marker_ref })
    }

    pub fn resume(&mut self, new_acceleration_view: u64) -> Result<(), RecoveryIssue> {
        self.apply(&RecoveryAction::ResumeNormalView { new_acceleration_view })?;
        self.recovered.clear();
        self.committed = 0;
        self.marker = None;
        Ok(())
    }

    fn apply(&mut self, action: &RecoveryAction) -> Result<(), RecoveryIssue> {
        self.state = crate::succession::transition_recovery(&self.state, action)?;
        Ok(())
    }
}
