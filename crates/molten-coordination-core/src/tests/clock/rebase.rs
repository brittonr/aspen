//! Committed clock basis transitions: checks before the single shared reading, remaining-TTL
//! re-anchoring, and refusals that leave the runtime unchanged.

fn next_clock(ticks: u64) -> super::harness::TestClock {
    super::harness::TestClock {
        time_basis_ref: crate::scripted::fixture_ref("kernel-next-basis"),
        ticks,
        fails: false,
    }
}

fn admitted(clock: super::harness::TestClock) -> crate::regime::AdmittedClock<super::harness::TestClock> {
    crate::regime::AdmittedClock { clock, admission: () }
}

fn transition(
    runtime: &mut super::harness::TestRuntime,
    clock: super::harness::TestClock,
    authority: &[String],
    reading: crate::chronology::SharedClockReading,
) -> Result<(), crate::machine::RuntimeError<&'static str>> {
    crate::regime::commit_clock_transition(
        runtime,
        admitted(clock),
        authority,
        |_, _, _| Ok(reading),
        &super::harness::NoPayloadScreen,
    )
    .map(|_| ())
}

// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
#[test]
fn a_committed_basis_change_reanchors_the_remaining_ttl_and_installs_the_clock() {
    let mut runtime = super::harness::runtime_at(100);
    let token = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_LOCK,
            operation: crate::vocab::OP_ACQUIRE,
            key: "resource:t",
            session: "holder",
            sequence: 1,
            payload: super::harness::lease_payload(50),
        }),
    )
    .token;
    let authority = vec![crate::scripted::fixture_ref("kernel-clock-authority")];
    let reading = crate::chronology::SharedClockReading {
        retiring_ticks: 120,
        next_ticks: 7,
    };
    let committed = crate::regime::commit_clock_transition(
        &mut runtime,
        admitted(next_clock(7)),
        &authority,
        |_, _, _| Ok(reading),
        &super::harness::NoPayloadScreen,
    )
    .expect("transition");
    assert_eq!(committed.from.ticks, 120);
    assert_eq!(committed.to.time_basis_ref, crate::scripted::fixture_ref("kernel-next-basis"));
    assert_eq!(runtime.clock().time_basis_ref, crate::scripted::fixture_ref("kernel-next-basis"));
    assert_eq!(runtime.state.time_ticks, 7);
    let lock = &runtime.state.locks["resource:t"];
    assert_eq!(lock.lease_expires_at, 7 + 30);
    assert_eq!(Some(lock.token_ref.clone()), token.map(|token| token.token_ref));
}

// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
#[test]
fn refused_basis_changes_never_read_the_clock_or_change_the_runtime() {
    let mut runtime = super::harness::runtime_at(100);
    super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_LOCK,
            operation: crate::vocab::OP_ACQUIRE,
            key: "resource:r",
            session: "holder",
            sequence: 1,
            payload: None,
        }),
    );
    let before = runtime.state.clone();
    assert_eq!(before.time_ticks, 100);
    let authority = vec![crate::scripted::fixture_ref("kernel-clock-authority")];
    let mut was_read = false;
    let same_basis = crate::regime::commit_clock_transition(
        &mut runtime,
        admitted(super::harness::TestClock::at(5)),
        &authority,
        |_, _, _| {
            was_read = true;
            Ok(crate::chronology::SharedClockReading {
                retiring_ticks: 100,
                next_ticks: 5,
            })
        },
        &super::harness::NoPayloadScreen,
    );
    assert!(matches!(same_basis, Err(crate::machine::RuntimeError::Coordination(_))));
    let no_authority = crate::regime::commit_clock_transition(
        &mut runtime,
        admitted(next_clock(5)),
        &[],
        |_, _, _| {
            was_read = true;
            Err("unreachable")
        },
        &super::harness::NoPayloadScreen,
    );
    assert!(matches!(no_authority, Err(crate::machine::RuntimeError::Coordination(_))));
    assert!(!was_read);
    let regressing = crate::chronology::SharedClockReading {
        retiring_ticks: 99,
        next_ticks: 5,
    };
    assert!(transition(&mut runtime, next_clock(5), &authority, regressing).is_err());
    let failing = crate::regime::commit_clock_transition(
        &mut runtime,
        admitted(next_clock(5)),
        &authority,
        |_, _, _| Err("no reading"),
        &super::harness::NoPayloadScreen,
    );
    assert!(matches!(failing, Err(crate::machine::RuntimeError::Clock("no reading"))));
    assert_eq!(runtime.state, before);
}
