//! The workload campaign: preflight, the control waves, one fault (or none) across the fault waves,
//! heal and recovery, stable membership, final reads on every endpoint, readiness, and the residual
//! check before teardown. The result is the retained campaign `molten reliability intake` reads;
//! anything short of bounded-live evidence is stated in `issues`, never hidden.

const NS_PER_MS: u64 = super::super::effects::NS_PER_MS;

/// One finished workload campaign.
pub struct Outcome {
    pub campaign: crate::live_reliability::intake::Campaign,
    pub fault: crate::live_reliability::fault::Profile,
    pub verdict: String,
    pub issues: Vec<String>,
}

impl Outcome {
    pub fn classification(&self) -> &'static str {
        if self.issues.is_empty() && self.verdict == "valid" {
            "bounded-live-valid"
        } else {
            "bounded-live-incomplete"
        }
    }
}

struct Run<'s, 'a> {
    session: &'s super::super::effects::Session<'a>,
    recorder: super::super::recorder::History,
    issues: Vec<String>,
    violations: Vec<String>,
}

// r[impl molten.testing.live_cohort_campaign]
pub fn workload(session: &super::super::effects::Session<'_>) -> Result<Outcome, super::super::Denial> {
    let admitted = session.admitted;
    let super::super::config::Scenario::Workload { fault } = &admitted.config.scenario else {
        return Err(super::super::Denial::new("scenario-is-not-a-workload"));
    };
    let plan = crate::live_reliability::generator::generate(&admitted.profile)
        .map_err(|issue| super::super::Denial::new(format!("plan:{}", issue.as_str())))?;
    crate::live_reliability::fault::admit_plan(&fault.fault, &plan).map_err(|issue| {
        let writes = crate::live_reliability::fault::catch_up_writes(&plan);
        super::super::Denial::new(format!("fault:{}:{writes}", issue.as_str()))
    })?;
    let selected = super::super::faults::select(admitted, &fault.fault)?;
    let statics = super::super::retained::statics(admitted, &plan, selected.as_ref())?;
    super::super::verify::preflight(session)?;
    let mut run = Run {
        session,
        recorder: super::super::recorder::History::new(statics.source_ref.clone()),
        issues: Vec::new(),
        violations: Vec::new(),
    };
    let (effects, closed) = run.execute(&plan, fault, selected.as_ref())?;
    debug_assert!(!closed.history.is_empty());
    debug_assert!(!closed.verdict.is_empty());
    let campaign = crate::live_reliability::intake::Campaign {
        profile: statics.profile,
        targets: statics.targets,
        product_profile: statics.product_profile,
        plan: statics.plan,
        source_artifact: statics.source_artifact,
        history: closed.history,
        rail_receipt: closed.rail_receipt,
        teardown: closed.teardown,
        reports: closed.reports,
        effects,
        readiness: closed.readiness,
    };
    Ok(Outcome {
        campaign,
        fault: fault.clone(),
        verdict: closed.verdict,
        issues: run.issues,
    })
}

type Effects = std::collections::BTreeMap<String, Vec<u8>>;

impl Run<'_, '_> {
    fn execute(
        &mut self,
        plan: &crate::live_reliability::generator::OperationPlan,
        fault: &crate::live_reliability::fault::Profile,
        selected: Option<&super::super::faults::Selected>,
    ) -> Result<(Effects, close::Closed), super::super::Denial> {
        let profile = self.session.admitted.profile.profile();
        let control = usize::try_from(profile.control_operations)
            .map_err(|_| super::super::Denial::new("control-operations-out-of-range"))?;
        let finals = plan.operations.len().saturating_sub(profile.endpoints.len());
        self.lifecycle("setup");
        let setup = super::super::retained::admissions(self.session, &self.session.config().hosts);
        self.lifecycle("control");
        self.segment(plan, 0..control)?;
        let mut effects = Effects::new();
        if let Some(selected) = selected {
            let record = self.fault(plan, control..finals, fault, selected)?;
            effects.insert(selected.id.to_owned(), record);
        } else {
            self.segment(plan, control..finals)?;
        }
        let is_ready = self.stabilize(fault);
        self.lifecycle("final-observation");
        self.final_reads(plan, finals)?;
        let admissions = super::super::retained::readmitted(self.session, &setup, selected);
        let readiness = super::super::retained::readiness(self.session, &setup, &admissions);
        self.require(readiness.len() == self.session.config().hosts.len(), "readiness-incomplete");
        let is_residual_free = self.session.is_residual_free();
        self.require(is_residual_free, "residual-fault-table");
        self.lifecycle("teardown");
        let effect_ref = effects.values().next().map(|record| super::super::digest(record));
        let recorder = std::mem::replace(&mut self.recorder, super::super::recorder::History::new(String::new()));
        let document = recorder.document(&self.session.admitted.profile, effect_ref.as_deref());
        let closed = self.close(plan, &document, readiness, (is_residual_free, is_ready))?;
        debug_assert!(control <= finals);
        debug_assert!(!closed.history.is_empty());
        Ok((effects, closed))
    }

    fn lifecycle(&mut self, phase: &str) -> u64 {
        self.recorder.lifecycle(phase, self.session.now_ns())
    }

    fn require(&mut self, holds: bool, issue: &str) {
        if !holds {
            self.issues.push(issue.to_owned());
        }
    }

    fn segment(
        &mut self,
        plan: &crate::live_reliability::generator::OperationPlan,
        range: core::ops::Range<usize>,
    ) -> Result<(), super::super::Denial> {
        let concurrency = usize::try_from(self.session.config().profile.concurrency)
            .map_err(|_| super::super::Denial::new("concurrency-out-of-range"))?;
        for operations in super::super::workload::waves(plan, range, concurrency) {
            self.record(super::super::workload::wave(
                self.session,
                operations,
                crate::live_reliability::protocol::Phase::Invoke,
            ))?;
        }
        Ok(())
    }

    fn record(&mut self, wave: super::super::workload::Wave) -> Result<(), super::super::Denial> {
        self.violations.extend(wave.violations);
        self.recorder.wave(&self.session.admitted.profile, &wave.attempts)
    }

    /// Selected, applied and observed stages, the fault waves, the hold, then heal and recovery.
    fn fault(
        &mut self,
        plan: &crate::live_reliability::generator::OperationPlan,
        range: core::ops::Range<usize>,
        profile: &crate::live_reliability::fault::Profile,
        selected: &super::super::faults::Selected,
    ) -> Result<Vec<u8>, super::super::Denial> {
        self.lifecycle("fault");
        self.recorder.fault(super::recorder::FaultEvent {
            fault_id: selected.id,
            phase: "selected",
            at_ns: self.session.now_ns(),
        });
        let (mut states, is_applied) = super::super::faults::apply(self.session, selected);
        let applied_ns = self.session.now_ns();
        self.recorder.fault(super::recorder::FaultEvent {
            fault_id: selected.id,
            phase: "applied",
            at_ns: applied_ns,
        });
        let mut is_observed = selected.is_observed_at_apply()
            && super::super::faults::observe(self.session, selected, &mut states, profile.heal_deadline_ms);
        if is_observed {
            self.recorder.fault(super::recorder::FaultEvent {
                fault_id: selected.id,
                phase: "observed",
                at_ns: self.session.now_ns(),
            });
        }
        self.segment(plan, range)?;
        self.session.hold_until(super::effects::HoldWindow {
            since_ns: applied_ns,
            bound_ms: selected.hold_ms,
        });
        if !selected.is_observed_at_apply() {
            is_observed = super::super::faults::observe(self.session, selected, &mut states, profile.heal_deadline_ms);
            if is_observed {
                self.recorder.fault(super::recorder::FaultEvent {
                    fault_id: selected.id,
                    phase: "observed",
                    at_ns: self.session.now_ns(),
                });
            }
        }
        let is_healed = super::super::faults::heal(self.session, selected, &mut states);
        self.lifecycle("heal");
        let is_recovered =
            super::super::faults::recover(self.session, selected, &mut states, profile.recovery_deadline_ms);
        self.lifecycle("recovery");
        // A disk loss is applied only once its member reported the rebuild it caused.
        let is_applied = is_applied && super::super::faults::has_entered_rebuild(selected, &states);
        for (holds, issue) in [
            (is_applied, "fault-not-applied"),
            (is_observed, "fault-not-observed"),
            (is_healed, "fault-not-healed"),
        ] {
            self.require(holds, issue);
        }
        self.require(is_recovered, "fault-not-recovered");
        let stages = [is_applied, is_observed, is_healed && is_recovered];
        let record = super::super::faults::effect_record(self.session, selected, &states, stages);
        debug_assert!(!selected.id.is_empty());
        debug_assert_eq!(stages.len(), 3);
        serde_json::to_vec_pretty(&record).map_err(|error| super::super::Denial::new(format!("encoding:{error}")))
    }

    /// Consecutive probe rounds in which every endpoint reports one Raft term and one known cohort
    /// leader, until the admitted count holds over the stable window (never shorter than one
    /// maximal election); then `ready`. A term or leader change restarts the count. Bounded by the
    /// profile's recovery timeout.
    // r[impl molten.testing.live_cohort_leader_stability]
    fn stabilize(&mut self, fault: &crate::live_reliability::fault::Profile) -> bool {
        let session = self.session;
        let recovery = &session.config().profile.recovery;
        let window_ns = super::super::verify::stable_window_ms(fault).saturating_mul(NS_PER_MS);
        let start = session.now_ns();
        debug_assert!(recovery.stable_membership_observations > 0);
        debug_assert!(recovery.timeout_ms > 0);
        let mut streak = None;
        while session.now_ns().saturating_sub(start) <= recovery.timeout_ms.saturating_mul(NS_PER_MS) {
            let agreed = super::super::verify::agreement(session);
            let at = session.now_ns();
            streak = agreed.map(|agreed| super::super::verify::Streak::extend(streak.take(), agreed, at));
            if let Some(streak) = &streak {
                self.recorder.lifecycle("stable-membership", at);
                if streak.is_ready(super::super::verify::ReadinessThreshold {
                    observations: recovery.stable_membership_observations,
                    window_ns,
                    at_ns: at,
                }) {
                    self.lifecycle("ready");
                    return true;
                }
            }
            session.ports.clock.sleep_ms(session.config().timing.probe_interval_ms);
        }
        self.issues.push("recovery-not-ready".into());
        false
    }

    /// One read per endpoint, in plan order, with its bounded retries; the last attempt of each
    /// must be answered `ok`.
    fn final_reads(
        &mut self,
        plan: &crate::live_reliability::generator::OperationPlan,
        start: usize,
    ) -> Result<(), super::super::Denial> {
        for operation in &plan.operations[start..] {
            let wave = super::super::workload::wave(
                self.session,
                std::slice::from_ref(operation),
                crate::live_reliability::protocol::Phase::FinalRead,
            );
            let is_ok = wave.attempts.last().is_some_and(|attempt| {
                matches!(attempt.outcome, crate::live_reliability::history::PublicOutcome::Acknowledged(Some(_)))
            });
            self.require(is_ok, "final-read-not-ok");
            self.record(wave)?;
        }
        Ok(())
    }
}

mod close;
