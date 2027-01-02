//! Semantic history v2 recorder. Attempts project through the model core's `project_attempt`;
//! every event is indexed by its final position, and fault stages after `selected` bind the
//! retained effect record's digest once the record is final.

/// One finished (or abandoned) attempt as the controller observed it.
#[derive(Debug, Clone)]
pub struct Attempt {
    pub operation: crate::live_reliability::generator::PlannedOperation,
    pub ordinal: u32,
    pub started_ns: u64,
    pub completed_ns: u64,
    pub outcome: crate::live_reliability::history::PublicOutcome,
}

pub struct History {
    source_artifact: String,
    events: Vec<crate::live_reliability::history::Event>,
}

#[derive(Clone, Copy)]
pub struct FaultEvent<'a> {
    pub fault_id: &'a str,
    pub phase: &'a str,
    pub at_ns: u64,
}

impl History {
    pub fn new(source_artifact: String) -> Self {
        Self {
            source_artifact,
            events: Vec::new(),
        }
    }

    pub fn lifecycle(&mut self, phase: &str, at_ns: u64) -> u64 {
        self.push(crate::live_reliability::history::Event::Lifecycle {
            event_index: 0,
            phase: phase.into(),
            controller_time_ns: at_ns,
        })
    }

    pub fn fault(&mut self, event: FaultEvent<'_>) -> u64 {
        self.push(crate::live_reliability::history::Event::Fault {
            event_index: 0,
            fault_attempt_id: event.fault_id.into(),
            phase: event.phase.into(),
            effect_record_ref: None,
            controller_time_ns: event.at_ns,
        })
    }

    /// One wave: invokes and completions merged in controller-time order, an invoke before any
    /// completion at the same instant.
    pub fn wave(
        &mut self,
        admitted: &crate::live_reliability::profile::Admitted,
        attempts: &[Attempt],
    ) -> Result<(), super::super::Denial> {
        let mut timed = Vec::with_capacity(attempts.len().saturating_mul(2));
        for attempt in attempts {
            let observation = crate::live_reliability::history::AttemptObservation {
                ordinal: attempt.ordinal,
                event_index: 0,
                started_ns: attempt.started_ns,
                completed_ns: attempt.completed_ns,
                source_artifact: self.source_artifact.clone(),
                outcome: attempt.outcome.clone(),
            };
            let projected =
                crate::live_reliability::history::project_attempt(admitted, &attempt.operation, &observation)
                    .map_err(|issue| super::super::Denial::new(format!("attempt-projection:{}", issue.as_str())))?;
            timed.extend(projected.into_iter().map(|event| (clock(&event), is_complete(&event), event)));
        }
        timed.sort_by_key(|(time, completes, _)| (*time, *completes));
        let before_len = self.events.len();
        for (_, _, event) in timed {
            self.push(event);
        }
        debug_assert!(self.events.len() >= before_len);
        debug_assert!(self.events.len().saturating_sub(before_len) >= attempts.len());
        Ok(())
    }

    /// The v2 document; `effect_ref` binds every non-`selected` fault stage.
    pub fn document(
        mut self,
        admitted: &crate::live_reliability::profile::Admitted,
        effect_ref: Option<&str>,
    ) -> crate::live_reliability::history::Document {
        for event in &mut self.events {
            if let crate::live_reliability::history::Event::Fault {
                phase,
                effect_record_ref,
                ..
            } = event
                && phase != "selected"
            {
                *effect_record_ref = effect_ref.map(str::to_owned);
            }
        }
        let completeness = completeness(&self.events);
        let profile = admitted.profile();
        let attempts =
            u64::from(profile.operations).saturating_mul(u64::from(profile.evidence.max_attempts_per_operation));
        debug_assert!(attempts >= u64::from(profile.operations));
        debug_assert!(!admitted.profile_ref().is_empty());
        crate::live_reliability::history::Document {
            schema_version: 2,
            workload_profile: admitted.profile_ref().into(),
            source_artifact: self.source_artifact,
            profile: crate::live_reliability::history::Profile {
                profile_id: admitted.profile_ref().into(),
                model: "register".into(),
                independent_key_decomposition: false,
                bounds: crate::live_reliability::history::CheckerBounds {
                    max_operations: attempts,
                    max_states: profile.evidence.checker_states,
                    max_branches: profile.evidence.checker_branches,
                    max_depth: attempts,
                    max_memo_bytes: profile.evidence.checker_memo_bytes,
                    max_reductions: profile.evidence.checker_reductions,
                },
            },
            completeness,
            events: self.events,
        }
    }

    fn push(&mut self, mut event: crate::live_reliability::history::Event) -> u64 {
        let index = self.events.len() as u64;
        set_index(&mut event, index);
        self.events.push(event);
        index
    }
}

fn completeness(events: &[crate::live_reliability::history::Event]) -> crate::live_reliability::history::Completeness {
    let count = |predicate: &dyn Fn(&crate::live_reliability::history::Event) -> bool| {
        events.iter().filter(|event| predicate(event)).count() as u64
    };
    let invocations = count(&|event| matches!(event, crate::live_reliability::history::Event::Invoke { .. }));
    let completions = count(&|event| matches!(event, crate::live_reliability::history::Event::Complete { .. }));
    let fault_phase = |wanted: &'static str| move |event: &crate::live_reliability::history::Event| matches!(event, crate::live_reliability::history::Event::Fault { phase, .. } if phase == wanted);
    crate::live_reliability::history::Completeness {
        invocations,
        completions,
        pending: invocations.saturating_sub(completions),
        applied_faults: count(&fault_phase("applied")),
        observed_faults: count(&fault_phase("observed")),
    }
}

fn clock(event: &crate::live_reliability::history::Event) -> u64 {
    match event {
        crate::live_reliability::history::Event::Invoke { controller_time_ns, .. }
        | crate::live_reliability::history::Event::Complete { controller_time_ns, .. }
        | crate::live_reliability::history::Event::Fault { controller_time_ns, .. }
        | crate::live_reliability::history::Event::Lifecycle { controller_time_ns, .. } => *controller_time_ns,
    }
}

fn is_complete(event: &crate::live_reliability::history::Event) -> bool {
    matches!(event, crate::live_reliability::history::Event::Complete { .. })
}

fn set_index(event: &mut crate::live_reliability::history::Event, index: u64) {
    match event {
        crate::live_reliability::history::Event::Invoke { event_index, .. }
        | crate::live_reliability::history::Event::Complete { event_index, .. }
        | crate::live_reliability::history::Event::Fault { event_index, .. }
        | crate::live_reliability::history::Event::Lifecycle { event_index, .. } => *event_index = index,
    }
}
