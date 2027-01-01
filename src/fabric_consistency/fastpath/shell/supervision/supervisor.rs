//! The supervised fast-path service: it owns the shell and steps it itself, restarts it with
//! bounded backoff after a failure, and drains and stops it on request.
//!
//! The base replica's owner keeps driving the replica and calls [`FastPathSupervisor::tick`] on
//! its turns; `tick` never fails and never waits on the fast path. A failed shell (a step error,
//! including a failed fast-path transport, or a restart that cannot reopen) falls back to the
//! original path at once: pending fast-path answers become uncertain and new submissions go to the
//! base replica. After the policy's backoff, once no original-path submission is pending, the
//! supervisor reopens the shell from its durable fast-acceptance table over fresh ports. More
//! failures within the restart window than the policy allows exhaust the budget: the service stays
//! original-only for good. Every deadline is a tick of the service's time port.

type Rollback = molten_fastpath_core::acceleration::ledger::RollbackEvidence;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SupervisionPhase {
    /// The service runs as started: live, or original-only when its decision keeps it inactive.
    Running,
    /// The live shell failed; the original path serves until a restart at `restart_tick`.
    BackingOff {
        restart_tick: u64,
    },
    /// The restart budget is spent: original-only until stopped.
    Exhausted,
    /// Rolled back by an operator: original-only until stopped.
    RolledBack,
    /// Refusing new submissions until the pending ones settle or `deadline_tick` passes.
    Draining {
        deadline_tick: u64,
    },
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisionStatus {
    pub phase: SupervisionPhase,
    pub restarts: u64,
    pub failures: u64,
    pub failures_in_window: usize,
    pub last_failure: Option<String>,
    pub service: super::super::FastPathStatusSnapshot,
}

pub struct FastPathSupervisor<T, R, B, F> {
    service: super::super::FastPathService<T, R, B>,
    factory: F,
    policy: super::super::SupervisionPolicy,
    phase: SupervisionPhase,
    /// Ticks of the failures inside the restart window, oldest first; at most one past the budget.
    window: std::collections::VecDeque<u64>,
    restarts: u64,
    failures: u64,
    last_failure: Option<String>,
}

impl<T, R, B, F> FastPathSupervisor<T, R, B, F>
where
    T: super::super::FastPathTransport,
    R: super::super::FastPathRouter,
    B: super::super::ProposalBuffer,
    F: FnMut() -> crate::failures::Result<super::super::FastPathPorts<T, R, B>>,
{
    /// Validate `policy` and start the service beside `replica` over the ports `factory` binds;
    /// each restart binds fresh ports from the same factory.
    pub fn start<P: super::super::BaseReplica>(
        decision: &molten_fastpath_core::acceleration::compose::AccelerationDecision,
        replica: &P,
        policy: super::super::SupervisionPolicy,
        mut factory: F,
    ) -> crate::failures::Result<Self> {
        policy.validate()?;
        let service = super::super::FastPathService::start(decision, replica, factory()?)?;
        Ok(Self {
            service,
            factory,
            policy,
            phase: SupervisionPhase::Running,
            window: std::collections::VecDeque::new(),
            restarts: 0,
            failures: 0,
            last_failure: None,
        })
    }

    pub fn client(&self) -> super::super::FastPathClient {
        self.service.client()
    }

    pub fn service(&self) -> &super::super::FastPathService<T, R, B> {
        &self.service
    }

    pub fn phase(&self) -> SupervisionPhase {
        self.phase
    }

    pub fn status(&self) -> crate::failures::Result<SupervisionStatus> {
        Ok(SupervisionStatus {
            phase: self.phase,
            restarts: self.restarts,
            failures: self.failures,
            failures_in_window: self.window.len(),
            last_failure: self.last_failure.clone(),
            service: self.service.status()?,
        })
    }

    /// One supervised turn beside `replica`: restart when the backoff has passed, step the service,
    /// and finish a drain once it settles. A failure is absorbed here, never returned.
    // r[impl molten.consensus.fast_path_acceleration.dual_path]
    pub async fn tick<P: super::super::BaseReplica>(&mut self, replica: &mut P) -> SupervisionPhase {
        let now = self.service.telemetry.tick();
        match self.phase {
            SupervisionPhase::Stopped => return self.phase,
            SupervisionPhase::BackingOff { restart_tick } if now >= restart_tick && self.service.is_quiescent() => {
                self.restart(replica);
            }
            _ => {}
        }
        if let Err(error) = self.service.step(replica).await {
            self.fail(&error);
        }
        if let SupervisionPhase::Draining { deadline_tick } = self.phase
            && (self.service.is_quiescent() || self.service.telemetry.tick() >= deadline_tick)
        {
            self.stop();
        }
        self.phase
    }

    /// Begin a graceful drain: new submissions are refused as retryable, and the service stops
    /// once its pending submissions settle or the policy's drain timeout passes.
    pub fn drain(&mut self) {
        if self.phase == SupervisionPhase::Stopped {
            return;
        }
        let timeout = super::super::telemetry::clock::ticks(self.policy.drain_timeout);
        self.service.begin_drain();
        self.phase = SupervisionPhase::Draining {
            deadline_tick: self.service.telemetry.tick().saturating_add(timeout),
        };
    }

    /// Stop now: buffered submissions are cancelled and pending ones answered uncertain.
    pub fn stop(&mut self) {
        self.service.stop();
        self.phase = SupervisionPhase::Stopped;
    }

    /// Roll the acceleration back; the service stays original-only and is never restarted.
    pub fn disable(&mut self, rollback: &Rollback) -> crate::failures::Result<String> {
        if !matches!(self.phase, SupervisionPhase::Stopped | SupervisionPhase::Draining { .. }) {
            self.phase = SupervisionPhase::RolledBack;
        }
        self.service.disable(rollback)
    }

    fn restart<P: super::super::BaseReplica>(&mut self, replica: &P) {
        match (self.factory)().and_then(|ports| self.service.reactivate(replica, ports)) {
            Ok(()) => {
                self.restarts = self.restarts.saturating_add(1);
                self.phase = SupervisionPhase::Running;
                tracing::info!(target: "molten_fastpath", restarts = self.restarts, "fast-path shell restarted");
            }
            Err(error) => self.fail(&error),
        }
    }

    /// Record a failure and fall back to the original path: back off within the budget, or
    /// exhaust it. A failure while draining stops the service; an exhausted or rolled-back
    /// service is already original-only and stays so.
    fn fail(&mut self, error: &crate::failures::Failure) {
        self.failures = self.failures.saturating_add(1);
        self.last_failure = Some(error.to_string());
        tracing::warn!(target: "molten_fastpath", %error, failures = self.failures, "fast-path shell failed");
        match self.phase {
            SupervisionPhase::Draining { .. } => return self.stop(),
            SupervisionPhase::Exhausted | SupervisionPhase::RolledBack | SupervisionPhase::Stopped => return,
            SupervisionPhase::Running | SupervisionPhase::BackingOff { .. } => {}
        }
        let now = self.service.telemetry.tick();
        let window = super::super::telemetry::clock::ticks(self.policy.restart_window);
        while self.window.front().is_some_and(|tick| now.saturating_sub(*tick) >= window) {
            self.window.pop_front();
        }
        self.window.push_back(now);
        let is_exhausted = usize::try_from(self.policy.max_restarts).is_ok_and(|budget| self.window.len() > budget);
        if is_exhausted {
            self.service.deactivate(super::super::InactiveReason::RestartBudgetExhausted);
            self.phase = SupervisionPhase::Exhausted;
            return;
        }
        self.service.deactivate(super::super::InactiveReason::ShellFailed);
        self.phase = SupervisionPhase::BackingOff {
            restart_tick: now.saturating_add(self.policy.backoff_ticks(self.window.len())),
        };
    }
}
