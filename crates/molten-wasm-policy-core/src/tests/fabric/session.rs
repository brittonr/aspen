//! Fencing, monotone sequence, reservation, poisoning, and offline replay tests for
//! `molten.wasm.component.fabric.v1`.
// r[verify molten.wasm_component.admitted_fabric_effect_world]

fn canonical_bytes(label: &str) -> alloc::vec::Vec<u8> {
    let value = molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::string("ok")]);
    molten_preserves_core::writer::encode_canonical(&value)
}

fn build_engine(fence: crate::fabric::session::Fence) -> crate::fabric::session::Engine {
    let ledger =
        crate::fabric::budget::Ledger::new(crate::fabric::budget::Tier::ActorTurn.limits()).expect("actor tier");
    crate::fabric::session::Engine::new(fence, ledger, super::policy::full_matrix())
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn fence_and_monotone_sequence_are_enforced_before_effect() {
    let fence = crate::fabric::session::Fence {
        generation: 7,
        incarnation: 2,
    };
    let mut policy = build_engine(fence);
    let req_bytes = canonical_bytes("state-put");
    let req_ref = crate::refs::content_ref(&req_bytes);
    let resp_bytes = canonical_bytes("state-put-ok");

    let stale_gen = crate::fabric::session::AdmissionRequest {
        fence: crate::fabric::session::Fence {
            generation: 6,
            incarnation: 2,
        },
        sequence: 0,
        operation: crate::fabric::Operation::StatePut,
        resource: "molten://state/k1",
        request_bytes: &req_bytes,
        declared_request_ref: &req_ref,
        fuel_cost: 250,
        requested_timeout_ms: 500,
    };
    assert_eq!(
        policy.admit_and_reserve(&stale_gen).expect_err("stale gen").class,
        crate::fabric::DenialClass::StaleFence
    );

    let bad_seq = crate::fabric::session::AdmissionRequest {
        fence,
        sequence: 1,
        ..stale_gen
    };
    assert_eq!(
        policy.admit_and_reserve(&bad_seq).expect_err("skipped seq").class,
        crate::fabric::DenialClass::NonMonotoneSequence
    );

    let ok_req = crate::fabric::session::AdmissionRequest {
        fence,
        sequence: 0,
        ..stale_gen
    };
    let token = policy.admit_and_reserve(&ok_req).expect("seq 0 reserved");
    let entry = policy.record_terminal_response(token, &resp_bytes).expect("seq 0 committed");
    assert_eq!(policy.next_expected_sequence(), 1);
    assert!(matches!(entry.outcome, crate::fabric::session::HostcallOutcome::Completed { .. }));
    assert_eq!(
        policy.admit_and_reserve(&ok_req).expect_err("replayed seq 0").class,
        crate::fabric::DenialClass::NonMonotoneSequence
    );
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn post_reservation_failure_poisons_and_blocks_silent_retry() {
    let fence = crate::fabric::session::Fence {
        generation: 7,
        incarnation: 2,
    };
    let mut policy = build_engine(fence);
    let req_bytes = canonical_bytes("actor-call");
    let req_ref = crate::refs::content_ref(&req_bytes);
    let req = crate::fabric::session::AdmissionRequest {
        fence,
        sequence: 0,
        operation: crate::fabric::Operation::ActorCall,
        resource: "molten://actor/peer-a",
        request_bytes: &req_bytes,
        declared_request_ref: &req_ref,
        fuel_cost: 250,
        requested_timeout_ms: 500,
    };
    let token = policy.admit_and_reserve(&req).expect("seq 0 reserved");
    let uncertain = policy
        .poison_after_reservation(token, crate::fabric::session::PoisonReason::LostResultAfterSubmission)
        .expect("poison recorded");
    assert_eq!(uncertain.outcome, crate::fabric::session::HostcallOutcome::Uncertain {
        reason: crate::fabric::session::PoisonReason::LostResultAfterSubmission,
    });
    assert!(policy.is_poisoned());

    let retry = crate::fabric::session::AdmissionRequest { sequence: 1, ..req };
    assert_eq!(
        policy.admit_and_reserve(&retry).expect_err("poison blocks retry").class,
        crate::fabric::DenialClass::SessionPoisoned
    );
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn offline_replay_requires_zero_adapters_and_halts_on_first_divergence() {
    let fence = crate::fabric::session::Fence {
        generation: 3,
        incarnation: 1,
    };
    let mut policy = build_engine(fence);
    let req_bytes = canonical_bytes("blob-get");
    let req_ref = crate::refs::content_ref(&req_bytes);
    let resp_bytes = canonical_bytes("blob-data");
    let req = crate::fabric::session::AdmissionRequest {
        fence,
        sequence: 0,
        operation: crate::fabric::Operation::BlobGet,
        resource: "molten://blob/obj-1",
        request_bytes: &req_bytes,
        declared_request_ref: &req_ref,
        fuel_cost: 100,
        requested_timeout_ms: 250,
    };
    let token = policy.admit_and_reserve(&req).expect("reserved");
    let recorded = policy.record_terminal_response(token, &resp_bytes).expect("recorded");

    let unsafe_env = crate::fabric::session::replay::Environment {
        live_adapter_count: 1,
        authority_grant_count: 0,
    };
    assert_eq!(
        crate::fabric::session::replay::verify_offline_step(unsafe_env, &recorded, &recorded)
            .expect_err("live adapter denied")
            .class,
        crate::fabric::DenialClass::ReplayEnvironmentUnsafe
    );

    let offline_env = crate::fabric::session::replay::Environment {
        live_adapter_count: 0,
        authority_grant_count: 0,
    };
    crate::fabric::session::replay::verify_offline_step(offline_env, &recorded, &recorded)
        .expect("exact offline replay passes");

    let mut tampered = recorded.clone();
    tampered.outcome = crate::fabric::session::HostcallOutcome::Completed {
        response_ref: crate::refs::content_ref(b"tampered"),
    };
    let diff = crate::fabric::session::replay::verify_offline_step(offline_env, &recorded, &tampered)
        .expect_err("tampered replay halts");
    assert_eq!(diff.class, crate::fabric::DenialClass::ReplayDivergence);
    assert!(diff.detail.contains("outcome"));
}
