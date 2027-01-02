//! View-boundary evidence of the node: one fast-commit range and one fallback tally per closed
//! view, and one recovery and one view transition per resumed view. Nothing is recorded per
//! acknowledgement or per frame.

type Ledger = molten_fastpath_core::acceleration::ledger::EvidencePayload;

fn record<D, B, R>(node: &mut super::super::FastPathReplica<D, B, R>, payload: Ledger) {
    node.effects.push(super::super::FastPathEffect::Evidence(Box::new(payload)));
}

/// Close the current view: flush its commit range and fallback counts, and end leadership.
// r[impl molten.consensus.fast_path_acceleration.evidence]
pub(in super::super) fn close_view<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
) {
    let tally = std::mem::take(&mut node.tally);
    let acceleration_view = node.log.scope().acceleration_view;
    if let Some(first_sequence) = tally.first {
        record(
            node,
            Ledger::FastCommitRange(molten_fastpath_core::acceleration::ledger::CommitRange {
                acceleration_view,
                base_term: node.term,
                first_sequence,
                last_sequence: tally.last,
                fast_committed: tally.fast_committed,
            }),
        );
    }
    if !tally.fallbacks.is_empty() {
        record(
            node,
            Ledger::Fallback(molten_fastpath_core::acceleration::ledger::FallbackTally {
                window_ref: format!("view-{acceleration_view}-term-{}", node.term),
                acceleration_view,
                base_term: node.term,
                counts: tally.fallbacks,
            }),
        );
    }
    super::lead::close_term(node);
    debug_assert!(node.lead.is_none());
    debug_assert!(node.tally.first.is_none());
}

/// Record the recovery sealed by the marker committed at `marker_index`, and the view it
/// resumed.
// r[impl molten.consensus.fast_path_acceleration.evidence]
pub(in super::super) fn record_recovery<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    planned: &super::recover::Planned,
    marker_index: u64,
) {
    let last_normal_view = planned.last_normal_view;
    let is_bounded =
        u32::try_from(planned.plan.ordered.len()).is_ok_and(|len| len <= node.config.resources.max_recovery_set);
    if is_bounded {
        record(
            node,
            Ledger::Recovery(molten_fastpath_core::acceleration::ledger::RecoveryEvidence {
                last_normal_view,
                resumed_view: node.term,
                base_term: node.term,
                ordered: planned.plan.ordered.clone(),
                marker_ref: planned.plan.marker.reference(),
                marker_index,
            }),
        );
    }
    let epoch = |view: u64| molten_fastpath_core::acceleration::ledger::ViewEpoch {
        acceleration_view: view,
        base_term: view,
        fencing_epoch: node.fencing_epoch,
    };
    record(
        node,
        Ledger::ViewTransition(molten_fastpath_core::acceleration::ledger::ViewTransition {
            from: epoch(last_normal_view),
            to: epoch(node.term),
            cause: molten_fastpath_core::acceleration::ledger::ViewCause::RecoveryResumed,
        }),
    );
    debug_assert!(!node.effects.is_empty());
    debug_assert!(marker_index >= 1);
}
