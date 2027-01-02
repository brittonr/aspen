//! What a child does for the parent: apply its numbered commands, submit puts through the service
//! (or straight to the base replica without one), forge or replay fast-path frames, record each
//! submission's answer, and publish its state.

use super::*;

type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Submission = crate::fabric_consistency::fastpath::shell::FastPathOperation;

fn outcome_name(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Committed => "committed",
        Outcome::Denied => "denied",
        Outcome::Retryable => "retryable",
        Outcome::Cancelled => "cancelled",
        Outcome::Uncertain => "uncertain",
    }
}

/// The session a node's forged operation uses, so the parent can look for its request ref.
pub(super) fn forged_session(node_id: &str, forgery: super::codec::script::Forgery) -> String {
    format!("forged-{node_id}-{}", forgery.as_str())
}

impl super::turn::Replica {
    /// Apply every numbered command the parent wrote, in order; true once one asks to stop.
    pub(super) async fn apply_commands(&mut self) -> crate::failures::Result<bool> {
        loop {
            let number = self.commands_done.saturating_add(1);
            let path = super::codec::script::command_path(&self.run_directory, &self.node_id, number);
            if !path.is_file() {
                return Ok(false);
            }
            let value = read_value(&path)?;
            let command = super::codec::script::command_of(&value)?;
            let is_stop = command == super::codec::script::Command::Stop;
            self.apply(command).await?;
            self.commands_done = number;
            if is_stop {
                return Ok(true);
            }
        }
    }

    async fn apply(&mut self, command: super::codec::script::Command) -> crate::failures::Result<()> {
        match command {
            super::codec::script::Command::Campaign => {
                let timer_ref = self.state().active_election_timer_ref.clone();
                self.handle(ReplicaEvent::ElectionTimeout { timer_ref }).await
            }
            super::codec::script::Command::Lapse => {
                self.lapsed_through = Some(self.state().current_term);
                self.handle(ReplicaEvent::LeaderContactLapsed).await
            }
            super::codec::script::Command::Heartbeat => self.heartbeat().await,
            super::codec::script::Command::Submit { puts, when } => {
                for put in puts {
                    let submission = super::support::profile::submission(self.state(), &put);
                    match when {
                        super::codec::script::When::Now => self.submit(submission).await?,
                        super::codec::script::When::Recovering => self.waiting.push(submission),
                    }
                }
                Ok(())
            }
            super::codec::script::Command::Set(switch, is_on) => {
                self.set(switch, is_on);
                Ok(())
            }
            super::codec::script::Command::Replay { to } => {
                let bytes = self.parts.wire.stale_accept(&to, self.state().current_term).ok_or_else(|| {
                    crate::failures::Failure::invalid_harness("no fast-path Accept of an earlier term to replay")
                })?;
                self.parts.wire.send_bytes(&to, bytes);
                Ok(())
            }
            super::codec::script::Command::Forge { to, forgery } => {
                let frame = self.forged(&to, forgery)?;
                let bytes = crate::fabric_consistency::fastpath::shell::encode_frame(&frame)?;
                self.parts.wire.send_bytes(&to, bytes);
                Ok(())
            }
            super::codec::script::Command::SwapAccepts { to } => {
                self.parts.wire.swap_next_accepts(&to);
                Ok(())
            }
            super::codec::script::Command::Stop => Ok(()),
        }
    }

    fn set(&mut self, switch: super::codec::script::Switch, is_on: bool) {
        match switch {
            super::codec::script::Switch::Isolate => {
                self.switches.is_isolated = is_on;
                self.parts.wire.set_isolated(is_on);
            }
            super::codec::script::Switch::HoldEntries => self.switches.is_holding_entries = is_on,
            super::codec::script::Switch::FastFirst => self.switches.is_fast_first = is_on,
            super::codec::script::Switch::Canonical => self.switches.is_canonical = is_on,
            super::codec::script::Switch::Rejoin => self.switches.is_rejoining = is_on,
        }
    }

    /// An `Accept` of a fresh operation under this node's own current view, with one binding
    /// changed by `forgery`.
    fn forged(
        &self,
        to: &str,
        forgery: super::codec::script::Forgery,
    ) -> crate::failures::Result<crate::fabric_consistency::fastpath::shell::FastPathFrame> {
        let state = self.state();
        let operation = super::support::profile::operation(&forged_session(&self.node_id, forgery), 1);
        let command = super::support::profile::put(&operation, "forged-key");
        let mut frame = crate::fabric_consistency::fastpath::shell::FastPathFrame {
            group_binding_ref: state.profile.group_binding_ref.clone(),
            from: self.node_id.clone(),
            to: to.to_owned(),
            term: state.current_term,
            fencing_epoch: state.profile.fencing_epoch,
            config_epoch: state.membership.config_epoch,
            message: crate::fabric_consistency::fastpath::shell::FastPathMessage::Accept {
                operation: Box::new(operation),
                command,
            },
        };
        match forgery {
            super::codec::script::Forgery::StaleFencing => {
                frame.fencing_epoch = frame.fencing_epoch.checked_sub(1).ok_or_else(|| {
                    crate::failures::Failure::invalid_harness("no fencing epoch precedes the replica's first")
                })?;
            }
            super::codec::script::Forgery::ForeignGroup => {
                frame.group_binding_ref = super::super::super::tests::test_ref("fastpath-live-foreign-group");
            }
            super::codec::script::Forgery::NotLeader if state.role == ReplicaRole::Leader => {
                return Err(crate::failures::Failure::invalid_harness("the term's leader cannot forge a non-leader frame"));
            }
            super::codec::script::Forgery::NotLeader => {}
        }
        debug_assert!(!frame.from.is_empty());
        debug_assert!(!frame.to.is_empty());
        Ok(frame)
    }

    /// Hand `submission` to the service, or propose it straight to the base replica without one.
    /// The service's answer is polled here once, so the submission enters the delivery channel now,
    /// in command order, and then after every turn, so it is recorded on the turn it settles.
    async fn submit(&mut self, submission: Submission) -> crate::failures::Result<()> {
        let request_ref = crate::fabric_consistency::fastpath::shell::request_ref(&submission.operation)?;
        let Some(shell) = self.parts.shell.as_ref() else {
            let proposal = super::support::profile::base_proposal(&submission)?;
            let _receipt = crate::fabric_consistency::fastpath::shell::BaseReplica::propose_base(
                &mut self.parts.node.service,
                &proposal,
            )
            .await;
            self.pending.push(super::turn::Pending { request_ref, answer: None });
            return Ok(());
        };
        let client = shell.client();
        let answer: super::turn::Answer = Box::pin(async move { client.submit(submission).await });
        self.pending.push(super::turn::Pending {
            request_ref,
            answer: Some(answer),
        });
        self.poll_answers();
        debug_assert!(!self.node_id.is_empty());
        debug_assert!(self.parts.shell.is_some());
        Ok(())
    }

    /// Record every answer that has settled, in submission order.
    fn poll_answers(&mut self) {
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        let mut unsettled = Vec::with_capacity(self.pending.len());
        for mut pending in std::mem::take(&mut self.pending) {
            let settled = match pending.answer.as_mut() {
                Some(answer) => match answer.as_mut().poll(&mut context) {
                    std::task::Poll::Ready(outcome) => Some(outcome),
                    std::task::Poll::Pending => None,
                },
                None => {
                    let is_committed = self.state().completed_requests.contains_key(&pending.request_ref);
                    is_committed.then_some(Outcome::Committed)
                }
            };
            match settled {
                Some(outcome) => self.record(pending.request_ref, outcome),
                None => unsettled.push(pending),
            }
        }
        self.pending = unsettled;
        debug_assert!(self.pending.len() <= self.pending.capacity());
        debug_assert!(!self.node_id.is_empty());
    }

    fn record(&mut self, request_ref: String, outcome: Outcome) {
        let is_base_committed = self.state().completed_requests.contains_key(&request_ref);
        self.replies.push(super::codec::state::Reply {
            request_ref,
            outcome: outcome_name(outcome).to_owned(),
            is_before_base_commit: outcome == Outcome::Committed && !is_base_committed,
        });
    }

    /// Record every settled answer, and submit the held-back puts once this node leads a term
    /// whose recovery has not resumed the view.
    pub(super) async fn settle_replies(&mut self) -> crate::failures::Result<()> {
        self.poll_answers();
        let node = self.parts.shell.as_ref().and_then(|shell| shell.service().node());
        let is_recovering = node.is_some_and(|node| {
            node.is_leading() && node.gate().state().phase != molten_fastpath_core::succession::RecoveryPhase::Normal
        });
        if is_recovering {
            for submission in std::mem::take(&mut self.waiting) {
                self.submit(submission).await?;
            }
        }
        Ok(())
    }

    /// Write the node's state when it changed since the last publication.
    pub(super) fn publish(&mut self) -> crate::failures::Result<()> {
        let value = super::codec::state::snapshot_value(&self.observe()?);
        let bytes = crate::codec::canonical_bytes(&value)?;
        if bytes != self.published {
            write_value(&super::node_file(&self.run_directory, &self.node_id, super::NodeFileKind::Snapshot), &value)?;
            self.published = bytes;
        }
        Ok(())
    }
}
