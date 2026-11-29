impl Listener {
    /// Retire the one session a dropped poll left counted, returning 0 or 1. A poll marks its
    /// session in flight once it counts it and clears the mark when it completes, so the mark
    /// survives only when the poll future was dropped mid-exchange (an ingress shutdown while a
    /// peer is mid-exchange or already gone). Any other counted session is a leak: it stays counted
    /// and drain still refuses.
    // r[impl molten.fabric_transport.cross_process_listener]
    pub(crate) fn retire_abandoned_sessions(&mut self) -> crate::error::Result<u64> {
        if !std::mem::take(&mut self.in_flight_session) {
            return Ok(0);
        }
        self.finish_listener_session()?;
        Ok(1)
    }

    fn mark_session_in_flight(&mut self) {
        self.in_flight_session = true;
        #[cfg(test)]
        self.accepted_sessions_probe.store(self.state.accepted_sessions, std::sync::atomic::Ordering::Release);
    }

    /// Test support: a shared view of `accepted_sessions` as of the latest poll to count a session,
    /// so a test can wait for a pump-owned poll to reach its session.
    #[cfg(test)]
    pub(crate) fn accepted_sessions_probe(&self) -> std::sync::Arc<std::sync::atomic::AtomicU64> {
        std::sync::Arc::clone(&self.accepted_sessions_probe)
    }

    // r[impl molten.fabric_transport.cross_process_listener]
    pub async fn drain_and_close(
        mut self,
        reason: ListenerDrainReason,
    ) -> crate::error::Result<ListenerCleanup> {
        self.state =
            apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::BeginDrain { reason })
                .map_err(|issues| validation_error("cross-process listener drain", &issues))?
                .next;
        self.close_draining(reason).await
    }

    async fn close_draining(mut self, reason: ListenerDrainReason) -> crate::error::Result<ListenerCleanup> {
        if self.state.active_sessions != 0 {
            return Err(crate::error::Failure::invalid_harness(
                "cross-process listener drain requires all sessions to be terminal",
            ));
        }
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::Close)
            .map_err(|issues| validation_error("cross-process listener close", &issues))?
            .next;
        self.endpoint.close().await;
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::BeginCleanup)
            .map_err(|issues| validation_error("cross-process listener cleanup", &issues))?
            .next;
        let cleanup_evidence_ref = cleanup_ref(
            &self.state.identity.listener_identity_ref,
            &self.endpoint_artifact.descriptor_ref,
            self.protocol.generation,
        );
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::CompleteCleanup {
            cleanup_evidence_ref: cleanup_evidence_ref.clone(),
        })
        .map_err(|issues| validation_error("cross-process listener cleanup completion", &issues))?
        .next;
        Ok(ListenerCleanup {
            listener_identity_ref: self.state.identity.listener_identity_ref.clone(),
            descriptor_ref: self.endpoint_artifact.descriptor_ref.clone(),
            generation: self.protocol.generation,
            drain_reason: reason,
            terminal_class: self.state.terminal_class.unwrap_or(ListenerTerminalClass::Clean),
            cleanup_evidence_ref,
        })
    }

    fn finish_listener_session(&mut self) -> crate::error::Result<()> {
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::SessionTerminal {
            callback_generation: self.protocol.generation,
        })
        .map_err(|issues| validation_error("cross-process listener session terminal", &issues))?
        .next;
        Ok(())
    }
}
