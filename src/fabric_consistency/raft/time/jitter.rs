//! Randomized election delays. A follower re-arms its election timer on every leader message, and
//! each draw spends the time profile's lifetime entropy budget, so the port keeps the drawn delay
//! until the timer fires or the replica's term or role changes.

use super::*;

/// One drawn election delay and the replica term and role it was drawn for.
pub(super) struct DrawnDelay {
    term: u64,
    role: ReplicaRole,
    ticks: u64,
    entropy_evidence_ref: String,
}

impl<S: CryptographicEntropySource> TokioReplicaPort<S> {
    /// The delay for `arm` and the evidence of the draw that chose it: the last drawn delay while
    /// the replica keeps its term and role and its timer has not fired, otherwise a new draw.
    /// Elections still draw anew, so randomization separates the candidates of every election.
    // r[impl molten.consensus.raft_timer_lifecycle_safety]
    pub(super) fn election_delay_for(&mut self, arm: ElectionArm) -> crate::failures::Result<(u64, String)> {
        let is_kept = |drawn: &&DrawnDelay| !arm.is_after_timeout && drawn.term == arm.term && drawn.role == arm.role;
        if let Some(drawn) = self.drawn_delay.as_ref().filter(is_kept) {
            return Ok((drawn.ticks, drawn.entropy_evidence_ref.clone()));
        }
        let (ticks, entropy_evidence_ref) = self.draw_election_delay()?;
        self.drawn_delay = Some(DrawnDelay {
            term: arm.term,
            role: arm.role,
            ticks,
            entropy_evidence_ref: entropy_evidence_ref.clone(),
        });
        Ok((ticks, entropy_evidence_ref))
    }

    fn draw_election_delay(&mut self) -> crate::failures::Result<(u64, String)> {
        let span = self
            .election_max_ticks
            .checked_sub(self.election_min_ticks)
            .and_then(|difference| difference.checked_add(1))
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft election span overflow"))?;
        let (transition, metadata) = self.entropy.draw(
            &self.profile,
            self.generation,
            &self.entropy_stream,
            crate::fabric_time::EntropyRequest::BoundedChoice { upper_exclusive: span },
        )?;
        let crate::fabric_time::EntropyValue::Choice(choice) = transition.value else {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft election entropy did not produce a bounded choice",
            ));
        };
        self.entropy_stream = transition.next;
        let election_ticks = self
            .election_min_ticks
            .checked_add(choice)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft election delay overflow"))?;
        debug_assert!(election_ticks >= self.election_min_ticks);
        debug_assert!(election_ticks <= self.election_max_ticks);
        Ok((election_ticks, crate::fabric_time::entropy_event(&metadata)?.evidence_ref))
    }
}
