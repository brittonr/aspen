//! The imperative fast-path service beside one base Raft replica.
//!
//! [`FastPathRuntime::start`] is a no-op for every decision but an admitted composite under the
//! experimental loopback harness selection (operator decision D1, compiled only under
//! `test-fixtures`): it never opens the fast-acceptance table, never binds or sends on the
//! fast-path transport, and leaves the base replica's events and evidence exactly as they would be
//! without it. Clients submit through a bounded delivery channel; an inactive service feeds each
//! submission straight to the base engine as the original path would. An active service drives the
//! node's effects in order: sends, base proposals, deliveries, and evidence.

type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;

/// Submissions the delivery channel buffers.
pub const MAX_FAST_PATH_SUBMISSIONS: usize = 64;

/// One client operation as the extension submits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathOperation {
    pub operation: molten_fastpath_core::quorate::OperationIdentity,
    pub command: molten_fastpath_core::acceleration::charter::BoundCommand,
    pub fencing_epoch: u64,
}

pub(super) struct Submission {
    pub(super) operation: FastPathOperation,
    pub(super) reply: tokio::sync::oneshot::Sender<Outcome>,
}

/// The client side of the delivery channel.
#[derive(Clone)]
pub struct FastPathClient {
    sender: tokio::sync::mpsc::Sender<Submission>,
}

impl FastPathClient {
    /// Submit one operation and wait for its normalized outcome; the path that committed it stays
    /// engine-private.
    // r[impl molten.consensus.fast_path_acceleration.dual_path]
    pub async fn submit(&self, operation: FastPathOperation) -> Outcome {
        let (reply, outcome) = tokio::sync::oneshot::channel();
        if self.sender.send(Submission { operation, reply }).await.is_err() {
            return Outcome::Cancelled;
        }
        outcome.await.unwrap_or(Outcome::Cancelled)
    }
}

pub(super) struct Active<T, R, B> {
    pub(super) node: super::FastPathReplica<super::RedbAcceptance, B, R>,
    pub(super) transport: T,
    pub(super) send_failures: u64,
}

pub struct FastPathRuntime<T, R, B> {
    pub(super) decision: Decision,
    pub(super) descriptor: Descriptor,
    pub(super) node_id: String,
    pub(super) inactive: Option<super::InactiveReason>,
    pub(super) active: Option<Active<T, R, B>>,
    sender: tokio::sync::mpsc::Sender<Submission>,
    pub(super) submissions: tokio::sync::mpsc::Receiver<Submission>,
    pub(super) replies: std::collections::BTreeMap<String, tokio::sync::oneshot::Sender<Outcome>>,
    pub(super) base_index: u64,
    pub(super) base_term: u64,
    pub(super) ledger: super::FastPathLedger,
    pub(super) telemetry: super::FastPathMeter,
    /// The node counters the last aggregate window closed at.
    pub(super) aggregated: super::FastPathCounters,
    /// Draining: new submissions are refused as retryable while pending ones settle.
    pub(super) is_draining: bool,
}

impl<T: super::FastPathTransport, R: super::FastPathRouter, B: super::ProposalBuffer> FastPathRuntime<T, R, B> {
    /// Start beside `replica`. Only an admitted loopback-harness composite that matches the replica
    /// opens the fast-acceptance table and binds the transport; every other decision is a no-op
    /// that records its admission evidence and leaves the base path untouched.
    // r[impl molten.consensus.fast_path_acceleration.profile]
    // r[impl molten.consensus.fast_path_acceleration.production_admission]
    pub fn start<P: super::BaseReplica>(
        decision: &Decision,
        replica: &P,
        ports: super::FastPathBindings<T, R, B>,
    ) -> crate::failures::Result<Self> {
        let state = replica.base_state();
        let super::FastPathBindings {
            descriptor,
            service_profile_ref,
            storage,
            transport,
            router,
            buffer,
            clock,
            sample_interval,
        } = ports;
        let telemetry = super::FastPathMeter::new(super::FastPathTicker::new(clock), sample_interval)?;
        let mut ledger = super::FastPathLedger::new(
            super::reporting::status::evidence_scope(&descriptor, &service_profile_ref, state),
            descriptor.resources,
            descriptor.non_claims.clone(),
        );
        let binding = super::reporting::status::replica_binding(&descriptor, state);
        let selection = descriptor.environment.selection;
        let admission =
            molten_fastpath_core::acceleration::ledger::AdmissionEvidence::observe(decision, selection, &binding);
        ledger.append(Payload::Admission(admission))?;
        let bound = (&storage, transport, router, buffer);
        let (inactive, active) = match super::activation::activate(decision, &descriptor, state, bound)? {
            Ok(active) => (None, Some(active)),
            Err(reason) => (Some(reason), None),
        };
        let (sender, submissions) = tokio::sync::mpsc::channel(MAX_FAST_PATH_SUBMISSIONS);
        debug_assert!(inactive.is_some() != active.is_some());
        debug_assert!(!state.node_id.is_empty());
        Ok(Self {
            decision: decision.clone(),
            descriptor,
            node_id: state.node_id.clone(),
            inactive,
            active,
            sender,
            submissions,
            replies: std::collections::BTreeMap::new(),
            base_index: state.commit_index,
            base_term: state.current_term,
            ledger,
            telemetry,
            aggregated: super::FastPathCounters::default(),
            is_draining: false,
        })
    }

    /// The client side of the delivery channel.
    pub fn client(&self) -> FastPathClient {
        FastPathClient {
            sender: self.sender.clone(),
        }
    }

    pub fn ledger(&self) -> &super::FastPathLedger {
        &self.ledger
    }

    /// The active node, when the fast path runs.
    pub fn node(&self) -> Option<&super::FastPathReplica<super::RedbAcceptance, B, R>> {
        self.active.as_ref().map(|active| &active.node)
    }

    /// The active transport, when the fast path runs.
    pub fn transport(&self) -> Option<&T> {
        self.active.as_ref().map(|active| &active.transport)
    }

    /// The service's measured telemetry.
    pub fn telemetry(&self) -> &super::FastPathMeter {
        &self.telemetry
    }

    /// The active node's routing port, when the fast path runs.
    pub fn router(&self) -> Option<&R> {
        self.active.as_ref().map(|active| active.node.router())
    }

    pub(super) fn resolve(&mut self, request_ref: &str, outcome: Outcome) {
        if outcome != Outcome::Committed {
            self.telemetry.forget(request_ref);
        }
        if let Some(reply) = self.replies.remove(request_ref) {
            let _delivered = reply.send(outcome);
        }
    }
}
