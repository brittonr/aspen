//! What the node reports beside its effects: the fault that stopped fast attempts, its counters,
//! and one path observation per settled attempt or original-path commit. The node reads no clock:
//! the service timestamps each observation from its time port and feeds the routing port the
//! measured telemetry.

type Observation = molten_fastpath_core::acceleration::helm::gauge::Observation;

/// Why the shell stopped routing new fast attempts; acceptance, recovery, and gating continue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeFault {
    TrackingBound,
    FencingChanged,
    CompactedBeforeObserved,
    RecoverySetOverEnvelope,
    Ledger,
    Recovery(molten_fastpath_core::succession::RecoveryIssue),
    Acceptance(molten_fastpath_core::acceleration::accept::AcceptanceIssue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NodeCounters {
    pub accepted: u64,
    pub acknowledged: u64,
    pub withheld: u64,
    pub persist_failures: u64,
    pub frames_sent: u64,
    pub frames_received: u64,
    pub frames_rejected: u64,
    pub fast_commits: u64,
    pub original_commits: u64,
    pub duplicates_suppressed: u64,
    pub recovered: u64,
    pub recovered_duplicates: u64,
    pub order_violations: u64,
    pub held: u64,
    pub fallbacks: u64,
    pub conflicts: u64,
    /// Submissions past the tracking bound, proposed to the base engine alone.
    pub original_only: u64,
}

/// How one operation's path settled, as the leader saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathOutcome {
    /// A fast attempt ended: committed fast, fell back on a conflict, or fell back otherwise
    /// (including an attempt the original path settled first).
    Fast {
        outcome: molten_fastpath_core::acceleration::helm::gauge::FastOutcome,
        purpose: molten_fastpath_core::acceleration::helm::gauge::AttemptPurpose,
    },
    /// The base log committed the operation the leader proposed.
    Original,
}

/// One path observation of the submission `request_ref`; the service measures its latency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathObservation {
    pub request_ref: String,
    pub outcome: PathOutcome,
}

impl<D: super::AcceptanceDurability, B: super::ProposalBuffer, R: super::FastPathRouter> super::FastPathNode<D, B, R> {
    /// The routing port this node consults.
    pub fn router(&self) -> &R {
        &self.router
    }

    /// The routing decision of the latest attempt this node routed, if any.
    pub fn last_route(&self) -> Option<molten_fastpath_core::acceleration::helm::RouteDecision> {
        self.last_route
    }

    /// Hand the routing port the service's measured telemetry, stamped at `tick` of its time port.
    pub fn observe_telemetry(&mut self, tick: u64, observations: &[Observation]) {
        self.router.observe(tick, observations);
    }

    pub(super) fn observe_path(&mut self, request_ref: &str, outcome: PathOutcome) {
        self.effects.push(super::NodeEffect::Observed(PathObservation {
            request_ref: request_ref.to_owned(),
            outcome,
        }));
    }

    /// The fast outcome of the in-flight attempt of `request_ref`, observed before it ends.
    pub(super) fn observe_attempt(
        &mut self,
        request_ref: &str,
        outcome: molten_fastpath_core::acceleration::helm::gauge::FastOutcome,
    ) {
        let purpose = self.lead.as_ref().and_then(|lead| lead.attempts.get(request_ref)).map(|attempt| attempt.purpose);
        if let Some(purpose) = purpose {
            self.observe_path(request_ref, PathOutcome::Fast { outcome, purpose });
        }
    }
}

/// Whether a routed attempt is a bounded probe or routed by policy.
pub(super) fn attempt_purpose(
    route: &molten_fastpath_core::acceleration::helm::RouteDecision,
) -> molten_fastpath_core::acceleration::helm::gauge::AttemptPurpose {
    match route.reason {
        molten_fastpath_core::acceleration::helm::RouteReason::Probe => {
            molten_fastpath_core::acceleration::helm::gauge::AttemptPurpose::Probe
        }
        _ => molten_fastpath_core::acceleration::helm::gauge::AttemptPurpose::Routed,
    }
}
