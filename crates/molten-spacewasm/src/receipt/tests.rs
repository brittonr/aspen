use super::*;

struct EventFixture<'a> {
    binding: &'a str,
    sequence: u64,
    kind: EventKind,
    spent: u64,
}

fn event(spec: EventFixture<'_>) -> Event {
    Event {
        kind: spec.kind,
        binding: spec.binding.into(),
        sequence: spec.sequence,
        resource: Resource {
            interpreter_bytes: 0,
            interpreter_peak: 0,
            ir_bytes: 0,
            ir_peak: 0,
            stack_bytes: 0,
            linear_bytes: 0,
            instruction_bound: spec.spent,
        },
    }
}

// r[verify molten.spacewasm_core.receipts]
#[test]
fn early_finish_distinguishes_grant_and_cumulative_work() {
    let reference = molten_preserves_shell::content_ref_from_bytes(b"facts");
    let binding = crate::continuation::Binding {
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
    let prior = crate::continuation::SegmentPlan::new(crate::continuation::SegmentPlanInput {
        logical_turn: 7,
        segment_ceiling: 8,
        total_ceiling: 24,
        prior_spent: 0,
    })
    .unwrap()
    .observe(8, crate::continuation::SegmentEnd::OutOfFuel)
    .unwrap();
    let finished = crate::continuation::SegmentPlan::new(crate::continuation::SegmentPlanInput {
        logical_turn: 9,
        segment_ceiling: 8,
        total_ceiling: 24,
        prior_spent: 8,
    })
    .unwrap()
    .observe(2, crate::continuation::SegmentEnd::Finished)
    .unwrap();
    let mut events = [
        event(EventFixture {
            binding: &identity,
            sequence: 0,
            kind: EventKind::Segment(prior),
            spent: 8,
        }),
        event(EventFixture {
            binding: &identity,
            sequence: 1,
            kind: EventKind::Lifecycle {
                phase: "yield",
                detail: "out-of-fuel".into(),
            },
            spent: 8,
        }),
        event(EventFixture {
            binding: &identity,
            sequence: 2,
            kind: EventKind::Segment(finished),
            spent: 10,
        }),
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

    let changed = crate::continuation::Binding {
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
    let plan = crate::continuation::SegmentPlan::new(crate::continuation::SegmentPlanInput {
        logical_turn: 9,
        segment_ceiling: 8,
        total_ceiling: 10,
        prior_spent: 8,
    })
    .unwrap();
    assert_eq!(plan.grant(), 2);
    let end = crate::continuation::SegmentEnd::OutOfFuel;
    let observed = plan.observe(2, end).unwrap();
    assert_eq!(observed.prior_spent(), 8);
    assert_eq!(observed.post_spent(), 10);
    assert_eq!(
        crate::continuation::SegmentPlan::new(crate::continuation::SegmentPlanInput {
            logical_turn: 10,
            segment_ceiling: 8,
            total_ceiling: 10,
            prior_spent: 10,
        }),
        Err(crate::continuation::Failure::TotalFuel)
    );
    for invalid in [0, 1, 3] {
        assert!(matches!(plan.observe(invalid, end), Err(crate::continuation::Failure::Proof(_))));
    }
}

fn observation() -> Observation {
    let reference = |bytes: &[u8]| molten_preserves_shell::content_ref_from_bytes(bytes);
    let output =
        molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record("answer", Vec::new())).unwrap();
    assert!(!output.is_empty());
    assert!(molten_preserves_shell::parse_canonical_bytes(&output).is_ok());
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
    actual.terminal = Terminal::Failed(crate::continuation::Failure::Trap("unreachable".into()));
    assert!(replay(&expected, &actual).is_err());
}

mod terminaltests {
    use super::*;

    fn failed(failure: crate::continuation::Failure, output: Output) -> Observation {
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
        let observation = failed(crate::continuation::Failure::InvalidOutput, Output::Rejected {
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
        let cause = crate::continuation::Failure::Uncertain("committed-assertion-response-lost".into());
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
        drift.hostcalls[0].response = Response::Failed(crate::continuation::Failure::Trap("host".into()));
        assert!(drift.validate().is_err());
    }

    #[test]
    fn equal_harness_or_proof_errors_never_establish_replay_agreement() {
        for failure in [
            crate::continuation::Failure::Harness("invalid-IR".into()),
            crate::continuation::Failure::Proof("terminal-state-unavailable".into()),
        ] {
            let observation = failed(failure, Output::Absent);
            assert!(replay(&observation, &observation).is_err());
        }
    }
}
