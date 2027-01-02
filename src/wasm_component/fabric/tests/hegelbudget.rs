//! Hegel property tests for `molten.wasm.component.fabric.v1` cumulative budget ceilings,
//! generation/incarnation fencing, monotone sequences, and permanent session poisoning.
// r[verify molten.wasm_component.admitted_fabric_effect_world]

fn draw_valid_limits(tc: &hegel::TestCase) -> molten_wasm_policy_core::fabric::budget::Limits {
    let max_single = tc.draw(hegel::generators::integers::<u64>().min_value(16).max_value(256));
    let extra_cum = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(512));
    let cleanup_ms = tc.draw(hegel::generators::integers::<u64>().min_value(10).max_value(200));
    let extra_deadline = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(800));
    molten_wasm_policy_core::fabric::budget::Limits {
        max_fuel: tc.draw(hegel::generators::integers::<u64>().min_value(50).max_value(1_000)),
        max_memory_bytes: tc.draw(hegel::generators::integers::<u64>().min_value(64).max_value(4_096)),
        max_single_hostcall_bytes: max_single,
        max_cumulative_hostcall_bytes: max_single.saturating_add(extra_cum),
        max_hostcalls_per_turn: tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(8)),
        epoch_deadline_ticks: tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(500)),
        epoch_tick_interval_ms: 1,
        host_future_deadline_ms: cleanup_ms.saturating_add(extra_deadline),
        host_cleanup_deadline_ms: cleanup_ms,
    }
}

fn step_budget_action(
    tc: &hegel::TestCase,
    ledger: &mut molten_wasm_policy_core::fabric::budget::Ledger,
    limits: molten_wasm_policy_core::fabric::budget::Limits,
) {
    let before = *ledger;
    match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(3)) {
        0 => {
            let fuel = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(400));
            let is_expected_ok = before.fuel_spent().saturating_add(fuel) <= limits.max_fuel;
            let res = ledger.charge_fuel(fuel);
            assert_eq!(res.is_ok(), is_expected_ok);
            if let Err(denial) = res {
                assert_eq!(denial.class, molten_wasm_policy_core::fabric::DenialClass::FuelExhausted);
                assert_eq!(*ledger, before);
            }
        }
        1 => {
            let mem = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(1_024));
            let is_expected_ok = before.memory_used_bytes().saturating_add(mem) <= limits.max_memory_bytes;
            let res = ledger.reserve_memory_bytes(mem);
            assert_eq!(res.is_ok(), is_expected_ok);
            if let Err(denial) = res {
                assert_eq!(denial.class, molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded);
                assert_eq!(*ledger, before);
            }
        }
        2 => {
            let fuel = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(300));
            let bytes = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(400));
            let expected_err = if before.fuel_spent().saturating_add(fuel) > limits.max_fuel {
                Some(molten_wasm_policy_core::fabric::DenialClass::FuelExhausted)
            } else if bytes > limits.max_single_hostcall_bytes
                || before.cumulative_hostcall_bytes().saturating_add(bytes) > limits.max_cumulative_hostcall_bytes
            {
                Some(molten_wasm_policy_core::fabric::DenialClass::HostcallByteBudgetExceeded)
            } else if before.hostcalls_used().saturating_add(1) > limits.max_hostcalls_per_turn {
                Some(molten_wasm_policy_core::fabric::DenialClass::HostcallCountExceeded)
            } else {
                None
            };
            let charge = molten_wasm_policy_core::fabric::budget::HostcallCharge {
                fuel_units: fuel,
                payload_bytes: bytes,
            };
            match (ledger.commit_outbound_hostcall(charge), expected_err) {
                (Ok(()), None) => {}
                (Err(denial), Some(expected)) => {
                    assert_eq!(denial.class, expected);
                    assert_eq!(*ledger, before);
                }
                (outcome, expected) => {
                    assert_eq!(outcome.err().map(|d| d.class), expected);
                }
            }
        }
        _ => {
            let timeout_ms = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_500));
            let res = ledger.validate_host_deadline_ms(timeout_ms);
            assert_eq!(res.is_ok(), timeout_ms > 0 && timeout_ms <= limits.host_future_deadline_ms);
            if let Err(denial) = res {
                assert_eq!(denial.class, molten_wasm_policy_core::fabric::DenialClass::HostDeadlineExceeded);
            }
        }
    }
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_cumulative_memory_byte_call_and_fuel_ceilings_are_atomic(tc: hegel::TestCase) {
    let limits = draw_valid_limits(&tc);
    let mut ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("valid limits");
    let steps = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(20));
    for _ in 0..steps {
        step_budget_action(&tc, &mut ledger, limits);
        assert!(ledger.fuel_spent() <= limits.max_fuel);
        assert!(ledger.memory_used_bytes() <= limits.max_memory_bytes);
        assert!(ledger.cumulative_hostcall_bytes() <= limits.max_cumulative_hostcall_bytes);
        assert!(ledger.hostcalls_used() <= limits.max_hostcalls_per_turn);
    }
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_stale_fence_non_monotone_sequence_and_poison_lock_session(tc: hegel::TestCase) {
    let active_fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(32)),
        incarnation: tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(16)),
    };
    let req_fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(32)),
        incarnation: tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(16)),
    };
    let req_seq = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(4));
    let is_poisoned_path = tc.draw(hegel::generators::booleans());

    let limits = molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits();
    let ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("ledger");
    let mut policy = molten_wasm_policy_core::fabric::session::Engine::new(
        active_fence,
        ledger,
        super::support::full_capability_matrix(),
    );
    let payload = super::support::canonical_record(crate::codec::FieldLabel("hegel-op"), "v1");
    let payload_ref = molten_preserves_core::identity::ContentRef::of_bytes(&payload).into_string();

    let req = molten_wasm_policy_core::fabric::session::AdmissionRequest {
        fence: req_fence,
        sequence: req_seq,
        operation: molten_wasm_policy_core::fabric::Operation::StatePut,
        resource: "molten://state/hegel-k",
        request_bytes: &payload,
        declared_request_ref: &payload_ref,
        fuel_cost: 50,
        requested_timeout_ms: 100,
    };
    let outcome = policy.admit_and_reserve(&req);
    if req_fence != active_fence {
        assert_eq!(outcome.expect_err("stale fence").class, molten_wasm_policy_core::fabric::DenialClass::StaleFence);
        assert_eq!(policy.next_expected_sequence(), 0);
        return;
    }
    if req_seq != 0 {
        assert_eq!(
            outcome.expect_err("non-monotone sequence").class,
            molten_wasm_policy_core::fabric::DenialClass::NonMonotoneSequence
        );
        assert_eq!(policy.next_expected_sequence(), 0);
        return;
    }
    let token = outcome.expect("exact active fence + sequence 0 must reserve");
    if is_poisoned_path {
        let entry = policy
            .poison_after_reservation(
                token,
                molten_wasm_policy_core::fabric::session::PoisonReason::LostResultAfterSubmission,
            )
            .expect("poison succeeds");
        assert!(matches!(entry.outcome, molten_wasm_policy_core::fabric::session::HostcallOutcome::Uncertain { .. }));
        assert!(policy.is_poisoned());
        let follow_up = molten_wasm_policy_core::fabric::session::AdmissionRequest {
            fence: active_fence,
            sequence: 1,
            operation: molten_wasm_policy_core::fabric::Operation::StatePut,
            resource: "molten://state/hegel-k2",
            request_bytes: &payload,
            declared_request_ref: &payload_ref,
            fuel_cost: 50,
            requested_timeout_ms: 100,
        };
        assert_eq!(
            policy.admit_and_reserve(&follow_up).expect_err("poisoned session blocks retry").class,
            molten_wasm_policy_core::fabric::DenialClass::SessionPoisoned
        );
    } else {
        let response = super::support::canonical_record(crate::codec::FieldLabel("state-ok"), "done");
        let entry = policy.record_terminal_response(token, &response).expect("terminal response commits");
        assert!(matches!(entry.outcome, molten_wasm_policy_core::fabric::session::HostcallOutcome::Completed { .. }));
        assert!(!policy.is_poisoned());
        assert_eq!(policy.next_expected_sequence(), 1);
    }
}
