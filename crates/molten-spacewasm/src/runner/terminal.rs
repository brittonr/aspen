impl super::Engine {
    pub fn instructions(&self) -> u64 {
        self.fuel
    }

    /// Cancellation is an explicit scheduler action under the retained actor fence.
    pub fn cancel(
        &mut self,
        context: &super::super::continuation::ResumeContext,
        reason: String,
    ) -> super::super::continuation::Progress {
        if self.terminal {
            return super::super::continuation::Progress::ProofFailed(super::super::continuation::Failure::Harness(
                "terminal-continuation-reused".into(),
            ));
        }
        if !self.admit_turn(context) {
            return self.terminate(Some(super::super::continuation::Failure::Denied("stale continuation".into())));
        }
        let failure = if reason.is_empty() || reason.len() > 256 {
            super::super::continuation::Failure::Denied("invalid-cancellation-reason".into())
        } else {
            super::super::continuation::Failure::Cancelled(reason)
        };
        self.terminate(Some(failure))
    }

    pub(super) fn terminate(
        &mut self,
        failure: Option<super::super::continuation::Failure>,
    ) -> super::super::continuation::Progress {
        if let Some(error) = failure.as_ref().filter(|error| error.is_proof_error()) {
            return self.proof_failed(error.clone());
        }
        let final_state = match super::state::identity(&mut self.store) {
            Ok(reference) => reference,
            Err(error) => return self.proof_failed(error),
        };
        let resource_class = failure
            .as_ref()
            .map_or("within-exact-profile", super::super::continuation::Failure::class)
            .to_owned();
        let terminal =
            failure.map_or(super::super::receipt::Terminal::Finished, super::super::receipt::Terminal::Failed);
        let observation = super::super::receipt::Observation {
            terminal,
            output: std::mem::replace(&mut self.output, super::super::receipt::Output::Absent),
            hostcalls: std::mem::take(&mut *self.shared.calls.borrow_mut()),
            resource_class,
            final_state,
        };
        if let Err(error) = observation.validate() {
            return self.proof_failed(super::super::continuation::Failure::Proof(error));
        }
        let identity = match observation.identity() {
            Ok(identity) => identity,
            Err(error) => return self.proof_failed(super::super::continuation::Failure::Proof(error)),
        };
        if self.fuel == 0 {
            self.event(super::LifecycleEvent {
                phase: "boundary",
                detail: "no-instruction-execution",
            });
        }
        self.event(super::LifecycleEvent {
            phase: "resource",
            detail: &observation.resource_class,
        });
        self.event(super::LifecycleEvent {
            phase: "terminal",
            detail: &identity,
        });
        self.terminal = true;
        self.release_guest();
        self.event(super::LifecycleEvent {
            phase: "cleanup",
            detail: "guest-code-stack-memory-released",
        });
        debug_assert!(self.terminal);
        debug_assert!(self.machine.is_none());
        super::super::continuation::Progress::Terminal(observation)
    }

    fn proof_failed(&mut self, error: super::super::continuation::Failure) -> super::super::continuation::Progress {
        self.event(super::LifecycleEvent {
            phase: "resource",
            detail: error.class(),
        });
        self.event(super::LifecycleEvent {
            phase: "proof-failure",
            detail: error.class(),
        });
        self.terminal = true;
        self.release_guest();
        self.event(super::LifecycleEvent {
            phase: "cleanup",
            detail: "guest-code-stack-memory-released",
        });
        super::super::continuation::Progress::ProofFailed(error)
    }

    pub(super) fn release_guest(&mut self) {
        self.machine = None;
        while self.store.pop_module().is_some() {}
        while self.code.pop().is_some() {}
    }
}
