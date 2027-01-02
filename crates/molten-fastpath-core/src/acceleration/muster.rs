//! Coordinator-side fast attempts: collect positioned acknowledgements and decide stable-view
//! admission.
//!
//! An [`AttemptCollector`] binds the fast and original submissions of one operation to their
//! canonical identity before any acknowledgement counts. `FastCommit` of
//! `verification/tla/ConsensusFastPath.tla` needs a superquorum that acknowledged one command at
//! one position behind one prefix, so same-view acknowledgements are grouped by position and
//! prefix and only the best-supported group reaches [`crate::quorate::evaluate_stable_view`], which
//! adds the superquorum size, every active proposer's promise and acknowledgement, and
//! original-path fallback. Divergent prefixes that keep the leading group below the superquorum are
//! the conflict that sends the operation to the original path.

type Acknowledgement = crate::acceleration::accept::PositionedAcknowledgement;
/// An acknowledged command position and the view-local prefix before it.
type GroupKey<'a> = (usize, &'a [crate::quorate::OperationIdentity]);

/// Everything an attempt is decided against, fixed when it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptScope {
    pub fast: crate::acceleration::tether::PathSubmission,
    pub original: crate::acceleration::tether::PathSubmission,
    /// The admitted replica set of the view; the attempt fans out to each of them.
    pub replicas: alloc::collections::BTreeSet<alloc::string::String>,
    pub active_proposers: alloc::collections::BTreeSet<alloc::string::String>,
    pub promises: alloc::vec::Vec<crate::quorate::ProposerPromise>,
    pub is_original_path_available: bool,
    /// `ResourceEnvelope::max_fanout_per_attempt`.
    pub fanout_bound: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum AttemptIssue {
    /// The acknowledgement names a different position or prefix than this replica's earlier one.
    ConflictingAcknowledgement,
    DualPath(crate::acceleration::tether::DualPathIssue),
    FanoutBoundExceeded,
    OperationMismatch,
    UnknownReplica,
}

impl core::fmt::Display for AttemptIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ConflictingAcknowledgement => formatter.write_str("conflicting-acknowledgement"),
            Self::DualPath(issue) => write!(formatter, "dual-path:{issue}"),
            Self::FanoutBoundExceeded => formatter.write_str("fanout-bound-exceeded"),
            Self::OperationMismatch => formatter.write_str("operation-mismatch"),
            Self::UnknownReplica => formatter.write_str("unknown-replica"),
        }
    }
}

impl core::error::Error for AttemptIssue {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckObservation {
    Recorded,
    Duplicate,
}

/// A fast commit: the operation is decided at its command position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastCommit {
    pub position: usize,
    pub operation: crate::quorate::OperationIdentity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptCollector {
    bound: crate::acceleration::tether::CanonicalOperation,
    scope: AttemptScope,
    acknowledgements: alloc::collections::BTreeMap<alloc::string::String, Acknowledgement>,
}

impl AttemptCollector {
    /// Start an attempt whose fast and original submissions carry one canonical identity.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn new(scope: AttemptScope) -> Result<Self, AttemptIssue> {
        let bound = crate::acceleration::tether::bind_dual_path(&scope.fast, &scope.original)
            .map_err(AttemptIssue::DualPath)?;
        let is_within_fanout = usize::try_from(scope.fanout_bound).is_ok_and(|bound| scope.replicas.len() <= bound);
        if !is_within_fanout {
            return Err(AttemptIssue::FanoutBoundExceeded);
        }
        Ok(Self {
            bound,
            scope,
            acknowledgements: alloc::collections::BTreeMap::new(),
        })
    }

    /// The canonical operation both paths carry, for
    /// [`crate::acceleration::tether::converge_path_result`].
    pub fn bound(&self) -> &crate::acceleration::tether::CanonicalOperation {
        &self.bound
    }

    /// Record one admitted replica's acknowledgement of this operation; acknowledgements of
    /// another view are kept so the decision falls back on the mixed view.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn observe_ack(&mut self, acknowledgement: Acknowledgement) -> Result<AckObservation, AttemptIssue> {
        let replica_id = &acknowledgement.acknowledgement.replica_id;
        if !self.scope.replicas.contains(replica_id) {
            return Err(AttemptIssue::UnknownReplica);
        }
        if acknowledgement.acknowledgement.operation != self.bound.identity {
            return Err(AttemptIssue::OperationMismatch);
        }
        match self.acknowledgements.get(replica_id) {
            Some(earlier) if *earlier == acknowledgement => Ok(AckObservation::Duplicate),
            Some(_) => Err(AttemptIssue::ConflictingAcknowledgement),
            None => {
                self.acknowledgements.insert(replica_id.clone(), acknowledgement);
                Ok(AckObservation::Recorded)
            }
        }
    }

    /// Decide the attempt from the acknowledgements observed so far.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn decide(&self, quorums: crate::envelope::DerivedQuorums) -> crate::quorate::StableViewDecision {
        crate::quorate::evaluate_stable_view(&self.stable_view_attempt(quorums), quorums)
    }

    /// The decided position when the attempt fast-commits.
    pub fn fast_commit(&self, quorums: crate::envelope::DerivedQuorums) -> Option<FastCommit> {
        if self.decide(quorums) != crate::quorate::StableViewDecision::FastCommitted {
            return None;
        }
        let ((position, _), _) = self.leading_group()?;
        Some(FastCommit {
            position,
            operation: self.bound.identity.clone(),
        })
    }

    /// The fast path's result for convergence: a commit, or a retryable outcome that stays
    /// engine-private because the original path still carries the operation.
    pub fn fast_result(
        &self,
        decision: &crate::quorate::StableViewDecision,
    ) -> crate::acceleration::tether::PathResult {
        let outcome = if *decision == crate::quorate::StableViewDecision::FastCommitted {
            crate::acceleration::tether::NormalizedOutcome::Committed
        } else {
            crate::acceleration::tether::NormalizedOutcome::Retryable
        };
        crate::acceleration::tether::PathResult {
            submission: self.scope.fast.clone(),
            outcome,
        }
    }

    /// The stable-view attempt of the leading position-and-prefix group plus every other-view
    /// acknowledgement. It is conflict-free when no other group exists or the leading group alone
    /// reaches the superquorum.
    pub fn stable_view_attempt(&self, quorums: crate::envelope::DerivedQuorums) -> crate::quorate::StableViewAttempt {
        let (other_views, same_view): (alloc::vec::Vec<&Acknowledgement>, alloc::vec::Vec<&Acknowledgement>) =
            self.acknowledgements.values().partition(|acknowledgement| !self.is_same_view(acknowledgement));
        let leading = self.leading_group().map(|(_, members)| members).unwrap_or_default();
        let is_conflict_free = leading.len() == same_view.len() || leading.len() >= quorums.superquorum;
        debug_assert!(leading.len() <= same_view.len());
        debug_assert_eq!(other_views.len().saturating_add(same_view.len()), self.acknowledgements.len());
        crate::quorate::StableViewAttempt {
            operation: self.bound.identity.clone(),
            original_operation: self.scope.original.operation.identity.clone(),
            acceleration_view: self.scope.fast.acceleration_view,
            base_view: self.scope.fast.base_view,
            conflict_free: is_conflict_free,
            replicas: self.scope.replicas.clone(),
            acknowledgements: other_views
                .into_iter()
                .chain(leading)
                .map(|acknowledgement| acknowledgement.acknowledgement.clone())
                .collect(),
            promises: self.scope.promises.clone(),
            active_proposers: self.scope.active_proposers.clone(),
            original_path_available: self.scope.is_original_path_available,
        }
    }

    fn is_same_view(&self, acknowledgement: &Acknowledgement) -> bool {
        acknowledgement.acknowledgement.acceleration_view == self.scope.fast.acceleration_view
            && acknowledgement.acknowledgement.base_view == self.scope.fast.base_view
    }

    /// The same-view group with the most members, the least position and prefix on a tie.
    fn leading_group(&self) -> Option<(GroupKey<'_>, alloc::vec::Vec<&Acknowledgement>)> {
        let mut groups: alloc::collections::BTreeMap<GroupKey<'_>, alloc::vec::Vec<&Acknowledgement>> =
            alloc::collections::BTreeMap::new();
        for acknowledgement in self.acknowledgements.values().filter(|ack| self.is_same_view(ack)) {
            let key = (acknowledgement.position, acknowledgement.prefix.as_slice());
            groups.entry(key).or_default().push(acknowledgement);
        }
        groups.into_iter().rev().max_by_key(|(_, members)| members.len())
    }
}
