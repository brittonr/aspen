impl super::Driver {
    pub(super) fn new(parts: super::Parts) -> Self {
        let port = super::super::super::native::callback::CommitPort::new(parts.sender.clone(), &parts.installation);
        Self {
            service: parts.service,
            ingress: parts.ingress,
            sender: parts.sender,
            control: parts.control,
            installation: parts.installation,
            timeout: parts.timeout,
            authority: parts.authority,
            port,
            is_uncertain: false,
        }
    }
    pub(super) fn application(&self) -> &super::super::super::Application {
        self.service.ports().application.handler()
    }
    pub(super) fn application_mut(&mut self) -> &mut super::super::super::Application {
        self.service.ports_mut().application.handler_mut()
    }
    pub(super) async fn apply(
        &mut self,
        event: crate::fabric_consistency::raft::ReplicaEvent,
    ) -> crate::failures::Result<()> {
        if matches!(
            self.service.handle_event(event).await,
            crate::fabric_consistency::raft::ReplicaExecutionOutcome::Failed(_)
        ) {
            self.is_uncertain = true;
            return Err(super::super::super::denied(super::super::super::Denial::Uncertain));
        }
        self.snapshot_if_due().await
    }
    /// Snapshot with the application's state ref once the retained applied entries reach the
    /// profile's threshold. A denied or failed snapshot makes the runtime uncertain.
    // r[impl molten.consensus.snapshot_threshold]
    async fn snapshot_if_due(&mut self) -> crate::failures::Result<()> {
        if !crate::fabric_consistency::raft::is_snapshot_due(self.service.state()) {
            return Ok(());
        }
        let application_state_ref = self.application().state_ref().as_str().to_string();
        let outcome = self
            .service
            .handle_event(crate::fabric_consistency::raft::ReplicaEvent::CreateSnapshot { application_state_ref })
            .await;
        if !matches!(outcome, crate::fabric_consistency::raft::ReplicaExecutionOutcome::Applied(_)) {
            self.is_uncertain = true;
            return Err(super::super::super::denied(super::super::super::Denial::Uncertain));
        }
        Ok(())
    }
    pub(super) async fn step(
        &mut self,
        deadline: std::pin::Pin<&mut tokio::time::Sleep>,
    ) -> crate::failures::Result<bool> {
        if self.is_uncertain {
            return Err(super::super::super::denied(super::super::super::Denial::Uncertain));
        }
        let event = tokio::select! {
            event = self.service.receive_event() => event?,
            incoming = self.ingress.next() => incoming?.event,
            _ = deadline => return Ok(false),
        };
        self.apply(event).await?;
        Ok(true)
    }
    pub(super) async fn commit(
        &mut self,
        binding: &crate::fabric::CanonicalPortBinding,
        effect: &crate::system_extension::TypedEffectRequest,
    ) -> crate::failures::Result<crate::system_extension::PortEffectOutput> {
        if self.is_uncertain {
            return Err(super::super::super::denied(super::super::super::Denial::Uncertain));
        }
        let command = super::authority::restage(self, binding, effect).await?;
        self.installation.validate_replica(self.service.state())?;
        self.application().store.ensure_serving()?;
        self.port.enqueue(binding, effect, &command)?;
        let result = self.wait_for_commit(&command, effect).await;
        if result.is_err() {
            self.is_uncertain = true;
        }
        result
    }
    async fn wait_for_commit(
        &mut self,
        command: &crate::fabric_consistency::raft::Command,
        effect: &crate::system_extension::TypedEffectRequest,
    ) -> crate::failures::Result<crate::system_extension::PortEffectOutput> {
        let deadline = tokio::time::sleep(self.timeout);
        tokio::pin!(deadline);
        loop {
            if let Some(proof) = super::proof::complete(self, command, effect)? {
                return Ok(proof);
            }
            if !self.step(deadline.as_mut()).await? {
                return Err(super::super::super::denied(super::super::super::Denial::Uncertain));
            }
        }
    }
}
