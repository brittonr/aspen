//! The service's lifecycle below its supervisor: falling back to the original path when the live
//! shell fails or is rolled back, reopening the live shell on restart, and draining and stopping.
//!
//! Falling back drops the live node and the fast-path transport. Every submission the live shell
//! still owed an answer is uncertain, since the base engine may yet commit it, and every later
//! submission goes to the base replica as the original path. Nothing here touches a base
//! transition: the replica keeps running whatever the shell does.

type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Rollback = molten_fastpath_core::acceleration::ledger::RollbackEvidence;

impl<T: super::super::FastPathTransport, R: super::super::FastPathRouter, B: super::super::ProposalBuffer>
    super::super::FastPathRuntime<T, R, B>
{
    /// Whether no client waits on an answer from this service.
    pub fn is_quiescent(&self) -> bool {
        self.replies.is_empty()
    }

    /// Fall back to the original path for `reason`. Submissions the live shell owed an answer are
    /// answered uncertain; an already inactive service keeps its original-path submissions.
    pub(in super::super) fn deactivate(&mut self, reason: super::super::InactiveReason) {
        if self.active.take().is_some() {
            self.answer_pending(Outcome::Uncertain);
        }
        self.inactive = Some(reason);
    }

    /// Reopen the live shell over fresh `ports` after a failure. The ports must carry the
    /// service's own descriptor, no original-path submission may still be pending, and the
    /// decision must still activate beside `replica`.
    pub(in super::super) fn reactivate<P: super::super::BaseReplica>(
        &mut self,
        replica: &P,
        ports: super::super::FastPathBindings<T, R, B>,
    ) -> crate::failures::Result<()> {
        if ports.descriptor != self.descriptor {
            return Err(crate::failures::Failure::invalid_harness("fast-path restart ports name another descriptor"));
        }
        if !self.is_quiescent() {
            return Err(crate::failures::Failure::invalid_harness(
                "fast-path restart waits for pending original-path submissions",
            ));
        }
        let bound = (&ports.storage, ports.transport, ports.router, ports.buffer);
        match super::super::activation::activate(&self.decision, &self.descriptor, replica.base_state(), bound)? {
            Ok(active) => {
                self.active = Some(active);
                self.inactive = None;
                self.aggregated = super::super::FastPathCounters::default();
                debug_assert!(self.active.is_some());
                debug_assert!(self.inactive.is_none());
                Ok(())
            }
            Err(reason) => {
                Err(crate::failures::Failure::invalid_harness(format!("fast-path restart stays inactive: {reason:?}")))
            }
        }
    }

    /// Roll the acceleration back: fall back to the original path, record the descriptor as
    /// disabled, and append the rollback record. The rollback holds even when the ledger refuses
    /// its record, which is then an error naming that refusal.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    pub fn disable(&mut self, rollback: &Rollback) -> crate::failures::Result<String> {
        self.deactivate(super::super::InactiveReason::RolledBack);
        self.descriptor.enablement = molten_fastpath_core::acceleration::blueprint::EnablementPosture::Disabled;
        self.ledger
            .append(molten_fastpath_core::acceleration::ledger::EvidencePayload::Rollback(rollback.clone()))?
            .ok_or_else(|| {
                crate::failures::Failure::invalid_harness(
                    "fast-path rollback applied; the ledger refused its record or is full",
                )
            })
    }

    /// Refuse new submissions as retryable while the pending ones settle.
    pub fn begin_drain(&mut self) {
        self.is_draining = true;
    }

    /// Stop: close the delivery channel, cancel submissions it still buffers, fall back, and
    /// answer every pending submission uncertain.
    pub fn stop(&mut self) {
        self.is_draining = true;
        self.submissions.close();
        for _ in 0..super::super::MAX_FAST_PATH_SUBMISSIONS {
            let Ok(submission) = self.submissions.try_recv() else {
                break;
            };
            let _cancelled = submission.reply.send(Outcome::Cancelled);
        }
        self.deactivate(super::super::InactiveReason::Stopped);
        self.answer_pending(Outcome::Uncertain);
    }

    fn answer_pending(&mut self, outcome: Outcome) {
        for (request_ref, reply) in std::mem::take(&mut self.replies) {
            self.telemetry.forget(&request_ref);
            let _answered = reply.send(outcome);
        }
    }
}
