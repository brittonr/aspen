impl super::Host {
    pub(super) fn admit(
        &self,
        request: &super::super::super::super::protocol::Request,
    ) -> std::result::Result<(), String> {
        super::admit_scope(&self.admission, request, self.replica.ports().application.handler().object_key())?;
        self.context.require_current("serve").map_err(|error| error.to_string())?;
        self.context.authorization.request(request).map_err(|error| error.to_string())?;
        Ok(())
    }

    pub(super) async fn execute(
        &mut self,
        request: &super::super::super::super::protocol::Request,
    ) -> super::super::super::super::protocol::Response {
        if request.phase == super::super::super::super::protocol::Phase::Teardown {
            return super::success(request, serde_json::Value::Null);
        }
        if request.phase == super::super::super::super::protocol::Phase::Probe {
            return self.probe(request).await;
        }
        if self.replica.state().role != crate::fabric_consistency::raft::ReplicaRole::Leader {
            return self.forward(request).await;
        }
        if request.phase == super::super::super::super::protocol::Phase::Recover {
            return self.recover(request).await;
        }
        if request.phase == super::super::super::super::protocol::Phase::Setup {
            // Readiness uses the same quorum-current public read as normal operations.
            return self.perform(request, false).await;
        }
        let is_write =
            request.operation.as_ref().and_then(|value| value.get("function")).and_then(|value| value.as_str())
                == Some("write");
        self.perform(request, is_write).await
    }

    async fn forward(
        &mut self,
        request: &super::super::super::super::protocol::Request,
    ) -> super::super::super::super::protocol::Response {
        match super::leader_route(&self.admission, self.replica.state().leader_id.as_deref(), request) {
            Ok(endpoint) => self.exchange_at(request, endpoint).await,
            Err(denial) => *denial,
        }
    }

    pub(in super::super::super) async fn apply(
        &mut self,
        event: crate::fabric_consistency::raft::ReplicaEvent,
    ) -> crate::failures::Result<()> {
        self.context.require_current("serve")?;
        let outcome = self.replica.handle_event(event).await;
        self.fail_stop.settle(outcome)?;
        self.snapshot_if_due().await
    }

    /// Snapshot with the registry's state ref once the retained applied entries reach the profile's
    /// threshold, so the log keeps room for new proposals. A denied or failed snapshot latches the
    /// same fail-stop as any other failed replica effect.
    // r[impl molten.consensus.snapshot_threshold]
    pub(super) async fn snapshot_if_due(&mut self) -> crate::failures::Result<()> {
        if !crate::fabric_consistency::raft::is_snapshot_due(self.replica.state()) {
            return Ok(());
        }
        let application_state_ref = self.replica.ports().application.handler().state_ref()?;
        let outcome = self
            .replica
            .handle_event(crate::fabric_consistency::raft::ReplicaEvent::CreateSnapshot { application_state_ref })
            .await;
        self.fail_stop.settle(outcome).map_err(|failure| self.fail_stop.latch(failure))
    }
}
