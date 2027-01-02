//! Leader-local public register operations: propose or read, then await the matching replica
//! observation.

impl super::Host {
    pub(in super::super::super) async fn perform(
        &mut self,
        request: &super::super::super::super::protocol::Request,
        is_write: bool,
    ) -> super::super::super::super::protocol::Response {
        if let Some(failure) = self.fail_stop.latched() {
            return super::super::super::super::protocol::uncertain(request, failure.to_string());
        }
        let request_ref = match request_ref(request) {
            Ok(reference) => reference,
            Err(error) => return super::denied(request, error.to_string()),
        };
        let event = match self.build_event(request, &request_ref, is_write) {
            Ok(event) => event,
            Err(response) => return *response,
        };
        // A cut-off leader would leave the operation to its deadline, holding the host's one
        // serving slot, so it refuses it here: after the write fence has judged a signed write and
        // before any replica effect. Writes are refused here, never in the Raft core, which must
        // append every proposal at its next index for the consensus fast path.
        // r[impl molten.consensus.reliability_leader_quorum_fail_fast]
        if crate::fabric_consistency::raft::is_cut_off_leader(self.replica.state()) {
            return super::denied(request, super::super::super::super::protocol::LEADER_WITHOUT_QUORUM.into());
        }
        let outcome = self.replica.handle_event(event).await;
        if let Some(response) = super::operation_response(&mut self.fail_stop, request, outcome) {
            return response;
        }
        if let Err(error) = super::dispatch::snapshot_if_due(self).await {
            return super::super::super::super::protocol::uncertain(request, error.to_string());
        }
        debug_assert!(!request_ref.is_empty());
        debug_assert!(self.fail_stop.latched().is_none());
        self.wait(request, &request_ref, is_write).await
    }

    fn build_event(
        &self,
        request: &super::super::super::super::protocol::Request,
        request_ref: &str,
        is_write: bool,
    ) -> std::result::Result<
        crate::fabric_consistency::raft::ReplicaEvent,
        Box<super::super::super::super::protocol::Response>,
    > {
        if !is_write {
            return Ok(crate::fabric_consistency::raft::ReplicaEvent::Read {
                request_ref: request_ref.to_owned(),
                mode: crate::fabric_consistency::ReadMode::Linearizable,
            });
        }
        // The leader-term fence precedes every effect of a signed write.
        // r[impl molten.consensus.reliability_replay_and_failstop]
        let fenced = request
            .authorization
            .as_ref()
            .ok_or_else(|| crate::failures::Failure::invalid_harness("signed write requires a client invocation"))
            .and_then(|invocation| {
                super::super::super::super::authority::require_write_fence(
                    invocation,
                    self.replica.state().current_term,
                )
            });
        if let Err(error) = fenced {
            return Err(Box::new(super::denied(request, error.to_string())));
        }
        let value = request
            .operation
            .as_ref()
            .and_then(|operation| operation.get("value"))
            .and_then(|value| value.get("value"))
            .and_then(|value| value.as_i64());
        let Some(value) = value else {
            return Err(Box::new(super::denied(request, "write-requires-admitted-integer".into())));
        };
        let registry = self.replica.ports().application.handler();
        let command_ref = match registry.command(value) {
            Ok(reference) => reference,
            Err(error) => return Err(Box::new(super::denied(request, error.to_string()))),
        };
        debug_assert!(!command_ref.is_empty());
        debug_assert!(!request_ref.is_empty());
        Ok(crate::fabric_consistency::raft::ReplicaEvent::Propose {
            request_ref: request_ref.to_owned(),
            command_ref,
            command_schema_ref: registry.schema_ref().to_string(),
        })
    }

    async fn wait(
        &mut self,
        request: &super::super::super::super::protocol::Request,
        reference: &str,
        is_write: bool,
    ) -> super::super::super::super::protocol::Response {
        debug_assert!(!reference.is_empty());
        debug_assert!(request.deadline_ms > 0);
        let expiry = tokio::time::sleep(std::time::Duration::from_millis(request.deadline_ms));
        tokio::pin!(expiry);
        loop {
            tokio::select! {
                observation = self.observations.recv() => {
                    let Some(observation) = observation else { return super::super::super::super::protocol::uncertain(request, "supervision-closed".into()); };
                    if let Some(outcome) = classify(&observation.kind, reference, is_write) {
                        return match outcome {
                            super::super::super::super::protocol::Outcome::Ok => super::success(request, if is_write { serde_json::Value::Null }
                                else { self.replica.ports().application.handler().value() }),
                            super::super::super::super::protocol::Outcome::Fail => super::denied(request, "replica-pre-effect-denial".into()),
                            super::super::super::super::protocol::Outcome::Info => super::super::super::super::protocol::uncertain(request, "replica-retryable".into()),
                        };
                    }
                }
                event = self.timers.recv() => {
                    let Some(event) = event else { return super::super::super::super::protocol::uncertain(request, "timer-closed".into()); };
                    if let Err(error) = super::dispatch::apply(self, event).await { return super::super::super::super::protocol::uncertain(request, error.to_string()); }
                    if let Some(response) = self.without_quorum(request, is_write) { return response; }
                }
                event = self.ingress.next() => {
                    match event {
                        Ok(event) => if let Err(error) = super::dispatch::apply(self, event.event).await { return super::super::super::super::protocol::uncertain(request, error.to_string()); },
                        Err(error) => return super::super::super::super::protocol::uncertain(request, error.to_string()),
                    }
                    if let Some(response) = self.without_quorum(request, is_write) { return response; }
                }
                _ = &mut expiry => return super::super::super::super::protocol::uncertain(request, "public-operation-deadline".into()),
            }
        }
    }

    /// The answer to an operation whose leader lost quorum contact while it waited, or `None` while
    /// it keeps contact (or no longer leads, when the new term decides the operation). A write's
    /// entry may still commit once a quorum returns, so it is uncertain; a read changes no state
    /// and was not answered, so it fails definitely.
    // r[impl molten.consensus.reliability_leader_quorum_fail_fast]
    fn without_quorum(
        &self,
        request: &super::super::super::super::protocol::Request,
        is_write: bool,
    ) -> Option<super::super::super::super::protocol::Response> {
        if !crate::fabric_consistency::raft::is_cut_off_leader(self.replica.state()) {
            return None;
        }
        let diagnostic = super::super::super::super::protocol::LEADER_WITHOUT_QUORUM.to_owned();
        Some(if is_write {
            super::super::super::super::protocol::uncertain(request, diagnostic)
        } else {
            super::denied(request, diagnostic)
        })
    }
}

fn classify(
    observation: &crate::fabric_consistency::raft::ReplicaObservationKind,
    reference: &str,
    is_write: bool,
) -> Option<super::super::super::super::protocol::Outcome> {
    match observation {
        crate::fabric_consistency::raft::ReplicaObservationKind::Proposal {
            request_ref,
            disposition,
            ..
        } if is_write && request_ref == reference => Some(match disposition {
            crate::fabric_consistency::raft::ProposalDisposition::Committed => {
                super::super::super::super::protocol::Outcome::Ok
            }
            crate::fabric_consistency::raft::ProposalDisposition::Denied => {
                super::super::super::super::protocol::Outcome::Fail
            }
            crate::fabric_consistency::raft::ProposalDisposition::Retryable
            | crate::fabric_consistency::raft::ProposalDisposition::Cancelled
            | crate::fabric_consistency::raft::ProposalDisposition::Uncertain => {
                super::super::super::super::protocol::Outcome::Info
            }
        }),
        crate::fabric_consistency::raft::ReplicaObservationKind::Read {
            request_ref,
            disposition,
            ..
        } if !is_write && request_ref == reference => Some(match disposition {
            crate::fabric_consistency::raft::ReadDisposition::Current => {
                super::super::super::super::protocol::Outcome::Ok
            }
            crate::fabric_consistency::raft::ReadDisposition::Denied => {
                super::super::super::super::protocol::Outcome::Fail
            }
            crate::fabric_consistency::raft::ReadDisposition::Retryable
            | crate::fabric_consistency::raft::ReadDisposition::Local => {
                super::super::super::super::protocol::Outcome::Info
            }
        }),
        crate::fabric_consistency::raft::ReplicaObservationKind::Proposal { .. }
        | crate::fabric_consistency::raft::ReplicaObservationKind::Read { .. }
        | crate::fabric_consistency::raft::ReplicaObservationKind::Lifecycle { .. } => None,
    }
}

fn request_ref(request: &super::super::super::super::protocol::Request) -> crate::failures::Result<String> {
    let operation = request.operation.as_ref();
    let field = |name: &str| operation.and_then(|value| value.get(name)).and_then(|value| value.as_str()).unwrap_or("");
    let value = operation.and_then(|value| value.get("value")).map(serde_json::Value::to_string).unwrap_or_default();
    crate::codec::canonical_hash(&crate::codec::record("live-registry-client-request-v1", vec![
        crate::codec::string(&request.run_id),
        crate::codec::string(field("id")),
        crate::codec::string(field("process")),
        crate::codec::string(field("object_key")),
        crate::codec::string(field("function")),
        crate::codec::string(&value),
    ]))
}

#[cfg(test)]
#[path = "operation/readreftests.rs"]
mod readreftests;
