// r[impl molten.spacewasm_core.receipts]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hostcall {
    pub name: String,
    pub request: String,
    pub response: Response,
    pub authority: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Returned(String),
    Failed(super::continuation::Failure),
}
impl Response {
    pub fn value(&self) -> preserves::IOValue {
        match self {
            Self::Returned(reference) => {
                molten_preserves_shell::record("reply-returned", vec![molten_preserves_shell::string(reference)])
            }
            Self::Failed(failure) => molten_preserves_shell::record("reply-failed", vec![failure.value()]),
        }
    }
    pub fn capacity(&self) -> u64 {
        match self {
            Self::Returned(reference) => crate::usize_to_u64(reference.capacity()),
            Self::Failed(failure) => failure.retained_bytes(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub terminal: Terminal,
    pub output: Output,
    pub hostcalls: Vec<Hostcall>,
    pub resource_class: String,
    pub final_state: String,
}

impl Observation {
    pub fn value(&self) -> preserves::IOValue {
        let calls = self
            .hostcalls
            .iter()
            .map(|call| {
                molten_preserves_shell::record("hostcall", vec![
                    molten_preserves_shell::string(&call.name),
                    molten_preserves_shell::string(&call.request),
                    call.response.value(),
                    molten_preserves_shell::string(&call.authority),
                ])
            })
            .collect();
        molten_preserves_shell::record("spacewasm-observation-v1", vec![
            self.terminal.value(),
            self.output.value(),
            molten_preserves_shell::sequence(calls),
            molten_preserves_shell::string(&self.resource_class),
            molten_preserves_shell::string(&self.final_state),
        ])
    }

    pub fn identity(&self) -> Result<String, String> {
        molten_preserves_shell::canonical_hash(&self.value()).map_err(|error| error.to_string())
    }

    pub fn validate(&self) -> Result<(), String> {
        molten_preserves_shell::validate_content_ref(&self.final_state).map_err(|e| e.to_string())?;
        if let Terminal::Failed(failure) = &self.terminal {
            if failure.is_proof_error() {
                return Err("harness/proof failure is not replay agreement".into());
            }
            if self.resource_class != failure.class() {
                return Err("terminal resource classification mismatch".into());
            }
        } else if !matches!(self.output, Output::Canonical(_)) || self.resource_class != "within-exact-profile" {
            return Err("successful terminal requires canonical output and admitted resources".into());
        }
        let is_malformed = self.terminal == Terminal::Failed(super::continuation::Failure::InvalidOutput);
        if is_malformed != matches!(self.output, Output::Rejected { .. }) {
            return Err("malformed-output terminal must retain the actual rejected bytes".into());
        }
        for (index, call) in self.hostcalls.iter().enumerate() {
            if !matches!(call.name.as_str(), "assert" | "send") {
                return Err("unknown terminal hostcall".into());
            }
            molten_preserves_shell::validate_content_ref(&call.request).map_err(|e| e.to_string())?;
            molten_preserves_shell::validate_content_ref(&call.authority).map_err(|e| e.to_string())?;
            match &call.response {
                Response::Returned(reference) => {
                    molten_preserves_shell::validate_content_ref(reference).map_err(|e| e.to_string())?;
                }
                Response::Failed(error) => {
                    if index + 1 != self.hostcalls.len() || self.terminal != Terminal::Failed(error.clone()) {
                        return Err("failed dispatch must be the exact terminal cause and last call".into());
                    }
                }
            }
        }
        match &self.output {
            Output::Absent => {}
            Output::Canonical(bytes) => {
                molten_preserves_shell::parse_canonical_bytes(bytes).map_err(|e| e.to_string())?;
            }
            Output::Rejected { bytes, issue } => {
                if issue.is_empty() || molten_preserves_shell::parse_canonical_bytes(bytes).is_ok() {
                    return Err("rejected output is not an actual canonical validation failure".into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Event {
    pub(super) kind: EventKind,
    pub binding: String,
    pub sequence: u64,
    pub resource: Resource,
}

#[derive(Clone, Debug)]
pub(super) enum EventKind {
    Segment(super::continuation::SegmentObservation),
    Lifecycle { phase: &'static str, detail: String },
}

impl Event {
    pub fn phase(&self) -> &'static str {
        match &self.kind {
            EventKind::Segment(_) => "segment",
            EventKind::Lifecycle { phase, .. } => phase,
        }
    }

    pub fn detail(&self) -> &str {
        match &self.kind {
            EventKind::Segment(segment) => segment.detail(),
            EventKind::Lifecycle { detail, .. } => detail,
        }
    }

    pub fn segment(&self) -> Option<&super::continuation::SegmentObservation> {
        match &self.kind {
            EventKind::Segment(segment) => Some(segment),
            EventKind::Lifecycle { .. } => None,
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.binding.capacity()
            + match &self.kind {
                EventKind::Segment(_) => 0,
                EventKind::Lifecycle { detail, .. } => detail.capacity(),
            }
    }

    pub fn value(&self) -> preserves::IOValue {
        molten_preserves_shell::record("spacewasm-event-v2", vec![
            molten_preserves_shell::string(self.phase()),
            molten_preserves_shell::string(&self.binding),
            molten_preserves_shell::u64_value(self.sequence),
            molten_preserves_shell::sequence(self.segment().map(|segment| vec![segment.value()]).unwrap_or_default()),
            molten_preserves_shell::string(self.detail()),
            self.resource.value(),
        ])
    }
}

pub(super) fn validate_events(events: &[Event], binding: &str) -> Result<(), String> {
    let mut spent = 0;
    for (index, event) in events.iter().enumerate() {
        if event.binding != binding || event.sequence != index as u64 {
            return Err("execution events lack exact binding or sequence".into());
        }
        if let Some(segment) = event.segment() {
            if segment.prior_spent() != spent {
                return Err("segment prior work does not match execution trace".into());
            }
            spent = segment.post_spent();
        }
        if event.resource.instruction_bound != spent {
            return Err("resource work does not match executed segments".into());
        }
    }
    Ok(())
}

pub fn replay(expected: &Observation, actual: &Observation) -> Result<String, String> {
    expected.validate()?;
    actual.validate()?;
    let class = if expected == actual { "match" } else { "mismatch" };
    let value = molten_preserves_shell::record("spacewasm-replay-v1", vec![
        molten_preserves_shell::string(class),
        molten_preserves_shell::string(expected.identity()?),
        molten_preserves_shell::string(actual.identity()?),
        molten_preserves_shell::string("experimental-not-release-evidence"),
    ]);
    let identity = molten_preserves_shell::canonical_hash(&value).map_err(|error| error.to_string())?;
    if expected == actual {
        Ok(identity)
    } else {
        Err(identity)
    }
}

#[derive(Clone, Debug)]
pub struct Resource {
    pub interpreter_bytes: u64,
    pub interpreter_peak: u64,
    pub ir_bytes: u64,
    pub ir_peak: u64,
    pub stack_bytes: u64,
    pub linear_bytes: u64,
    /// Cumulative counted work, not a segment grant or profile ceiling.
    pub instruction_bound: u64,
}

impl Resource {
    fn value(&self) -> preserves::IOValue {
        molten_preserves_shell::record("spacewasm-resource-v1", vec![
            molten_preserves_shell::u64_value(self.interpreter_bytes),
            molten_preserves_shell::u64_value(self.interpreter_peak),
            molten_preserves_shell::u64_value(self.ir_bytes),
            molten_preserves_shell::u64_value(self.ir_peak),
            molten_preserves_shell::u64_value(self.stack_bytes),
            molten_preserves_shell::u64_value(self.linear_bytes),
            molten_preserves_shell::u64_value(self.instruction_bound),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Terminal {
    Finished,
    Failed(super::continuation::Failure),
}
impl Terminal {
    pub fn value(&self) -> preserves::IOValue {
        match self {
            Self::Finished => molten_preserves_shell::record("finished", Vec::new()),
            Self::Failed(failure) => molten_preserves_shell::record("failed", vec![failure.value()]),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Absent,
    Canonical(Vec<u8>),
    Rejected { bytes: Vec<u8>, issue: String },
}
impl Output {
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Absent => None,
            Self::Canonical(bytes) | Self::Rejected { bytes, .. } => Some(bytes),
        }
    }
    pub fn capacity(&self) -> u64 {
        match self {
            Self::Absent => 0,
            Self::Canonical(bytes) => crate::usize_to_u64(bytes.capacity()),
            Self::Rejected { bytes, issue } => {
                crate::usize_to_u64(bytes.capacity()).saturating_add(crate::usize_to_u64(issue.capacity()))
            }
        }
    }
    pub fn value(&self) -> preserves::IOValue {
        match self {
            Self::Absent => molten_preserves_shell::record("output-absent", Vec::new()),
            Self::Canonical(bytes) => molten_preserves_shell::record("canonical-output", vec![
                molten_preserves_shell::string(molten_preserves_shell::content_ref_from_bytes(bytes)),
                molten_preserves_shell::u64_value(bytes.len() as u64),
            ]),
            Self::Rejected { bytes, issue } => molten_preserves_shell::record("rejected-output", vec![
                molten_preserves_shell::string(molten_preserves_shell::content_ref_from_bytes(bytes)),
                molten_preserves_shell::u64_value(bytes.len() as u64),
                molten_preserves_shell::string(issue),
            ]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(binding: &str, sequence: u64, kind: EventKind, spent: u64) -> Event {
        Event {
            kind,
            binding: binding.into(),
            sequence,
            resource: Resource {
                interpreter_bytes: 0,
                interpreter_peak: 0,
                ir_bytes: 0,
                ir_peak: 0,
                stack_bytes: 0,
                linear_bytes: 0,
                instruction_bound: spent,
            },
        }
    }

    // r[verify molten.spacewasm_core.receipts]
    #[test]
    fn early_finish_receipt_distinguishes_grant_and_cumulative_work() {
        let reference = molten_preserves_shell::content_ref_from_bytes(b"facts");
        let binding = super::super::continuation::Binding {
            actor: "actor".into(),
            generation: 2,
            artifact: reference.clone(),
            profile: reference.clone(),
            input: reference.clone(),
            authority: reference.clone(),
            resource: reference.clone(),
            effects: reference,
        };
        let identity = binding.identity().unwrap();
        let prior = super::super::continuation::SegmentPlan::new(7, 8, 24, 0)
            .unwrap()
            .observe(8, super::super::continuation::SegmentEnd::OutOfFuel)
            .unwrap();
        let finished = super::super::continuation::SegmentPlan::new(9, 8, 24, 8)
            .unwrap()
            .observe(2, super::super::continuation::SegmentEnd::Finished)
            .unwrap();
        let mut events = [
            event(&identity, 0, EventKind::Segment(prior), 8),
            event(
                &identity,
                1,
                EventKind::Lifecycle {
                    phase: "yield",
                    detail: "out-of-fuel".into(),
                },
                8,
            ),
            event(&identity, 2, EventKind::Segment(finished), 10),
        ];
        assert!(validate_events(&events, &identity).is_ok());
        let encoded = events[2].value();
        let fields = molten_preserves_shell::simple_record_fields(&encoded, "spacewasm-event-v2", 6).unwrap();
        assert_eq!(fields[1].as_string().as_deref(), Some(identity.as_str()));
        assert_eq!(
            molten_preserves_shell::value_to_iovalue(&fields[3]),
            molten_preserves_shell::sequence(vec![molten_preserves_shell::record(
                "spacewasm-segment-v1",
                [9, 8, 24, 8, 8, 10].into_iter().map(molten_preserves_shell::u64_value).collect(),
            )])
        );
        let encoded = events[1].value();
        let fields = molten_preserves_shell::simple_record_fields(&encoded, "spacewasm-event-v2", 6).unwrap();
        assert_eq!(molten_preserves_shell::value_to_iovalue(&fields[3]), molten_preserves_shell::sequence(Vec::new()));

        let changed = super::super::continuation::Binding {
            generation: 3,
            ..binding
        };
        assert!(validate_events(&events, &changed.identity().unwrap()).is_err());
        events[1].resource.instruction_bound += 1;
        assert!(validate_events(&events, &identity).is_err());
    }

    // r[verify molten.spacewasm_core.resources]
    #[test]
    fn last_segment_uses_only_remaining_fuel() {
        let plan = super::super::continuation::SegmentPlan::new(9, 8, 10, 8).unwrap();
        assert_eq!(plan.grant(), 2);
        let end = super::super::continuation::SegmentEnd::OutOfFuel;
        let observed = plan.observe(2, end).unwrap();
        assert_eq!(observed.prior_spent(), 8);
        assert_eq!(observed.post_spent(), 10);
        assert_eq!(
            super::super::continuation::SegmentPlan::new(10, 8, 10, 10),
            Err(super::super::continuation::Failure::TotalFuel)
        );
        for invalid in [0, 1, 3] {
            assert!(matches!(plan.observe(invalid, end), Err(super::super::continuation::Failure::Proof(_))));
        }
    }

    fn observation() -> Observation {
        let reference = |bytes: &[u8]| molten_preserves_shell::content_ref_from_bytes(bytes);
        let output =
            molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record("answer", Vec::new())).unwrap();
        Observation {
            terminal: Terminal::Finished,
            output: Output::Canonical(output),
            hostcalls: vec![
                Hostcall {
                    name: "assert".into(),
                    request: reference(b"request-a"),
                    response: Response::Returned(reference(b"response-a")),
                    authority: reference(b"authority-a"),
                },
                Hostcall {
                    name: "send".into(),
                    request: reference(b"request-b"),
                    response: Response::Returned(reference(b"response-b")),
                    authority: reference(b"authority-b"),
                },
            ],
            resource_class: "within-exact-profile".into(),
            final_state: reference(b"state-a"),
        }
    }

    #[test]
    fn replay_rejects_reordered_effects_even_with_equal_output() {
        let expected = observation();
        let mut actual = expected.clone();
        actual.hostcalls.swap(0, 1);
        assert!(replay(&expected, &actual).is_err());
        assert_ne!(expected.identity().unwrap(), actual.identity().unwrap());
    }

    #[test]
    fn replay_requires_terminal_resource_and_final_state_agreement() {
        let expected = observation();
        assert!(replay(&expected, &expected).is_ok());
        let mut actual = expected.clone();
        actual.final_state = molten_preserves_shell::content_ref_from_bytes(b"state-b");
        assert!(replay(&expected, &actual).is_err());
        actual = expected.clone();
        actual.resource_class = "allocation-exhausted".into();
        assert!(replay(&expected, &actual).is_err());
        actual = expected.clone();
        actual.terminal = Terminal::Failed(super::super::continuation::Failure::Trap("unreachable".into()));
        assert!(replay(&expected, &actual).is_err());
    }
}

#[cfg(test)]
mod terminaltests {
    use super::*;

    fn failed(failure: super::super::continuation::Failure, output: Output) -> Observation {
        Observation {
            resource_class: failure.class().into(),
            terminal: Terminal::Failed(failure),
            output,
            hostcalls: Vec::new(),
            final_state: molten_preserves_shell::content_ref_from_bytes(b"observed-memory-and-globals"),
        }
    }

    #[test]
    fn rejected_output_is_not_absent_or_successful_output() {
        let observation = failed(super::super::continuation::Failure::InvalidOutput, Output::Rejected {
            bytes: vec![0xff],
            issue: "canonical-validation-failed".into(),
        });
        assert!(replay(&observation, &observation).is_ok());
        let mut absent = observation.clone();
        absent.output = Output::Absent;
        assert!(absent.validate().is_err());
        let mut other_bytes = observation.clone();
        other_bytes.output = Output::Rejected {
            bytes: vec![0xff, 0xff],
            issue: "canonical-validation-failed".into(),
        };
        assert!(other_bytes.validate().is_ok());
        assert!(replay(&observation, &other_bytes).is_err());
    }

    #[test]
    fn uncertainty_preserves_cause_failed_call_and_observed_state() {
        let cause = super::super::continuation::Failure::Uncertain("committed-assertion-response-lost".into());
        let mut observation = failed(cause.clone(), Output::Absent);
        observation.hostcalls.push(Hostcall {
            name: "assert".into(),
            request: molten_preserves_shell::content_ref_from_bytes(b"canonical-request"),
            response: Response::Failed(cause),
            authority: molten_preserves_shell::content_ref_from_bytes(b"verified-authority"),
        });
        assert!(replay(&observation, &observation).is_ok());
        let mut drift = observation.clone();
        drift.final_state = molten_preserves_shell::content_ref_from_bytes(b"different-observed-state");
        assert!(replay(&observation, &drift).is_err());
        drift = observation.clone();
        drift.hostcalls[0].response = Response::Failed(super::super::continuation::Failure::Trap("host".into()));
        assert!(drift.validate().is_err());
    }

    #[test]
    fn equal_harness_or_proof_errors_never_establish_replay_agreement() {
        for failure in [
            super::super::continuation::Failure::Harness("invalid-IR".into()),
            super::super::continuation::Failure::Proof("terminal-state-unavailable".into()),
        ] {
            let observation = failed(failure, Output::Absent);
            assert!(replay(&observation, &observation).is_err());
        }
    }
}
