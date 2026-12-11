//! View-boundary evidence of the node: one fast-commit range and one fallback tally per closed
//! view, and one recovery and one view transition per resumed view. Nothing is recorded per
//! acknowledgement or per frame.

type Ledger = molten_fastpath_core::acceleration::ledger::EvidencePayload;

impl<D: super::super::AcceptanceDurability, B: super::super::ProposalBuffer, R: super::super::FastPathRouter>
    super::super::FastPathNode<D, B, R>
{
    fn record(&mut self, payload: Ledger) {
        self.effects.push(super::super::NodeEffect::Evidence(Box::new(payload)));
    }

    /// Close the current view: flush its commit range and fallback counts, and end leadership.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    pub(in super::super) fn close_view(&mut self) {
        let tally = std::mem::take(&mut self.tally);
        let acceleration_view = self.log.scope().acceleration_view;
        if let Some(first_sequence) = tally.first {
            self.record(Ledger::FastCommitRange(molten_fastpath_core::acceleration::ledger::CommitRange {
                acceleration_view,
                base_term: self.term,
                first_sequence,
                last_sequence: tally.last,
                fast_committed: tally.fast_committed,
            }));
        }
        if !tally.fallbacks.is_empty() {
            self.record(Ledger::Fallback(molten_fastpath_core::acceleration::ledger::FallbackTally {
                window_ref: format!("view-{acceleration_view}-term-{}", self.term),
                acceleration_view,
                base_term: self.term,
                counts: tally.fallbacks,
            }));
        }
        self.close_leadership();
    }

    /// Record the recovery sealed by the marker committed at `marker_index`, and the view it
    /// resumed.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    pub(in super::super) fn record_recovery(&mut self, planned: &super::super::recover::Planned, marker_index: u64) {
        let last_normal_view = planned.last_normal_view;
        let is_bounded =
            u32::try_from(planned.plan.ordered.len()).is_ok_and(|len| len <= self.config.resources.max_recovery_set);
        if is_bounded {
            self.record(Ledger::Recovery(molten_fastpath_core::acceleration::ledger::RecoveryEvidence {
                last_normal_view,
                resumed_view: self.term,
                base_term: self.term,
                ordered: planned.plan.ordered.clone(),
                marker_ref: planned.plan.marker.reference(),
                marker_index,
            }));
        }
        let epoch = |view: u64| molten_fastpath_core::acceleration::ledger::ViewEpoch {
            acceleration_view: view,
            base_term: view,
            fencing_epoch: self.fencing_epoch,
        };
        self.record(Ledger::ViewTransition(molten_fastpath_core::acceleration::ledger::ViewTransition {
            from: epoch(last_normal_view),
            to: epoch(self.term),
            cause: molten_fastpath_core::acceleration::ledger::ViewCause::RecoveryResumed,
        }));
    }
}
