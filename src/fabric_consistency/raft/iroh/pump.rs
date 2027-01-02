use super::*;

impl<S: ReplicaFrameSource> ReplicaIngressPump<S> {
    /// Pump frames from `source` until cancellation or a listener failure. Deliveries draw from a
    /// budget of `delivery_cap` per `delivery_window`; a spent budget stops polling until the
    /// window ends and then refills. A rejected connection (failed or stalled handshake, session
    /// failure, undecodable payload, or unauthenticated sender) is dropped, counted and logged; it
    /// never ends ingress, so one stalled or hostile peer cannot stop delivery from the others. A
    /// shutdown that cancels a poll mid-session retires that one session, and counts and logs it.
    // r[impl molten.consensus.long_running_service_bounds]
    // r[impl molten.fabric_transport.raft_peer_auth_and_isolation]
    pub fn spawn_source(source: S, config: ReplicaIngressConfig) -> crate::failures::Result<Self> {
        validate_ingress_config(&config)?;
        debug_assert!(config.event_cap > 0);
        debug_assert!(config.delivery_cap > 0);
        let (event_sender, events) = tokio::sync::mpsc::channel(config.event_cap);
        let (cancel, mut cancellation) = tokio::sync::oneshot::channel();
        let dropped_frames = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let dropped = std::sync::Arc::clone(&dropped_frames);
        let authentication_failures = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let unauthenticated = std::sync::Arc::clone(&authentication_failures);
        let abandoned_sessions = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let abandoned = std::sync::Arc::clone(&abandoned_sessions);
        let task = tokio::spawn(async move {
            let mut source = source;
            let mut budget = config.delivery_cap;
            let mut window = tokio::time::interval(config.delivery_window);
            window.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // The first tick establishes the window without spending an interval.
            window.tick().await;
            loop {
                if budget == 0 {
                    tokio::select! {
                        _ = &mut cancellation => return Ok(source),
                        _ = window.tick() => {
                            budget = config.delivery_cap;
                            continue;
                        }
                    }
                }
                let polled = tokio::select! {
                    _ = &mut cancellation => {
                        retire_abandoned(&mut source, &abandoned, &config.session_ref)?;
                        return Ok(source);
                    }
                    polled = source.poll_frame(&config.session_ref, config.accept_timeout) => polled?,
                };
                match polled {
                    Ok(Some(event)) => {
                        tokio::select! {
                            _ = &mut cancellation => return Ok(source),
                            sent = event_sender.send(event) => {
                                sent.map_err(|_| crate::failures::Failure::invalid_harness("live Raft ingress consumer closed"))?;
                            }
                        }
                        // A pending read or queue admission may have crossed the refill boundary.
                        if std::future::poll_fn(|cx| std::task::Poll::Ready(window.poll_tick(cx).is_ready())).await {
                            budget = config.delivery_cap;
                        }
                        budget = budget.saturating_sub(1);
                    }
                    Err(rejected) => {
                        record_rejected_frame(&rejected, &dropped, &unauthenticated, &config.session_ref);
                    }
                    Ok(None) => {}
                }
            }
        });
        Ok(Self {
            events,
            cancel: Some(cancel),
            task: Some(task),
            dropped_frames,
            authentication_failures,
            abandoned_sessions,
        })
    }

    pub async fn next(&mut self) -> crate::failures::Result<S::Frame> {
        self.events.recv().await.ok_or_else(|| {
            crate::failures::Failure::invalid_harness("live Raft ingress pump terminated before delivery")
        })
    }

    /// The next delivered frame if one is already queued, without waiting.
    pub fn try_next(&mut self) -> Option<S::Frame> {
        self.events.try_recv().ok()
    }

    /// Rejected connections dropped since the pump started, authentication failures included.
    pub fn dropped_frames(&self) -> u64 {
        self.dropped_frames.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Connections dropped because the authenticated endpoint is not admitted or is not the
    /// admitted endpoint of the envelope's sender.
    pub fn authentication_failures(&self) -> u64 {
        self.authentication_failures.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Sessions retired because shutdown cancelled their poll mid-exchange. Ingress delivered no
    /// event from them, though a peer cut off in its close wait may already hold an
    /// acknowledgement.
    pub fn abandoned_sessions(&self) -> u64 {
        self.abandoned_sessions.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub async fn shutdown(self) -> crate::failures::Result<S> {
        self.shutdown_counting_abandoned().await.0
    }

    /// Stop ingress and return the source with `abandoned_sessions`, read once the task has ended
    /// so the count is exact even when the shutdown itself failed.
    pub async fn shutdown_counting_abandoned(mut self) -> (crate::failures::Result<S>, u64) {
        let source = self.stop().await;
        (source, self.abandoned_sessions())
    }

    async fn stop(&mut self) -> crate::failures::Result<S> {
        let cancel = self.cancel.take().ok_or_else(|| {
            crate::failures::Failure::invalid_harness("live Raft ingress cancellation handle is absent")
        })?;
        let _cancel_result = cancel.send(());
        let task = self
            .task
            .take()
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft ingress task handle is absent"))?;
        task.await.map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("live Raft ingress task failed: {error}"))
        })?
    }
}

fn record_rejected_frame(
    rejected: &RejectedReplicaFrame,
    dropped: &std::sync::atomic::AtomicU64,
    unauthenticated: &std::sync::atomic::AtomicU64,
    session_ref: &str,
) {
    let count = dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1);
    let is_unauthenticated = matches!(rejected, RejectedReplicaFrame::Unauthenticated(_));
    if is_unauthenticated {
        unauthenticated.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    tracing::warn!(
        target: "molten_fabric_consistency",
        session_ref = %session_ref,
        dropped_frames = count,
        error = %rejected.failure(),
        is_unauthenticated,
        "dropped rejected live Raft ingress connection"
    );
}

/// A poll dropped mid-exchange leaves its one session counted; retire it so the returned listener
/// can drain, and count and log it so the cancelled exchange is never mistaken for a completed one.
fn retire_abandoned<S: ReplicaFrameSource>(
    source: &mut S,
    abandoned: &std::sync::atomic::AtomicU64,
    session_ref: &str,
) -> crate::failures::Result<()> {
    let retired = source.retire_abandoned_sessions()?;
    if retired == 0 {
        return Ok(());
    }
    let count = abandoned.fetch_add(retired, std::sync::atomic::Ordering::Relaxed).saturating_add(retired);
    tracing::warn!(
        target: "molten_fabric_consistency",
        session_ref = %session_ref,
        abandoned_sessions = count,
        "retired a live Raft ingress session that shutdown cancelled mid-exchange"
    );
    Ok(())
}

impl<S: ReplicaFrameSource> Drop for ReplicaIngressPump<S> {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _cancel_result = cancel.send(());
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

pub(in super::super) fn validate_ingress_config(config: &ReplicaIngressConfig) -> crate::failures::Result<()> {
    crate::codec::validate_content_ref(&config.session_ref)?;
    if config.accept_timeout.is_zero() {
        return Err(crate::failures::Failure::invalid_harness("live Raft ingress timeout must be positive"));
    }
    if config.event_cap == 0 || config.event_cap > MAX_REPLICA_INGRESS_EVENTS {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft ingress capacity is outside its static bound",
        ));
    }
    if config.delivery_cap == 0 || config.delivery_cap > MAX_REPLICA_INGRESS_DELIVERIES {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft ingress delivery limit is outside its static bound",
        ));
    }
    if config.delivery_window.is_zero() || config.delivery_window > MAX_REPLICA_INGRESS_DELIVERY_WINDOW {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft ingress delivery window is outside its static bound",
        ));
    }
    debug_assert!(config.event_cap <= MAX_REPLICA_INGRESS_EVENTS);
    debug_assert!(config.delivery_cap <= MAX_REPLICA_INGRESS_DELIVERIES);
    Ok(())
}
