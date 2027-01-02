//! Live six-interface execution, Wasmtime 49 component roundtrip, zero-adapter offline replay,
//! tampered-log `first_divergence`, and non-canonical guest output tests.
// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.system_extension.fabric_component_execution]

use super::super::ports::EffectLogPort;

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[tokio::test]
async fn six_interfaces_live_and_offline_roundtrip() {
    let fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: 2,
        incarnation: 5,
    };
    let limits = molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits();
    let ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("ledger");
    let log = std::sync::Arc::new(super::super::ports::InMemoryEffectLog::new());
    let host = std::sync::Arc::new(super::super::ports::InMemory::new("actor-sdk-1", 123_456));
    let mut session = super::super::adapter::HostSession::new(super::super::adapter::SessionConfig {
        active_fence: fence,
        budget: ledger,
        capabilities: super::support::full_capability_matrix(),
        effect_log: log.clone(),
        host_port: host,
        cancellation: super::super::adapter::CancellationOwner::new(),
    });
    let ops = [
        (molten_wasm_policy_core::fabric::Operation::DataspaceAssert, "molten://dataspace/fact-1"),
        (molten_wasm_policy_core::fabric::Operation::ActorSend, "molten://actor/peer-1"),
        (molten_wasm_policy_core::fabric::Operation::StatePut, "molten://state/counter"),
        (molten_wasm_policy_core::fabric::Operation::BlobPut, "molten://blob/chunk-1"),
        (molten_wasm_policy_core::fabric::Operation::TimeLogicalNow, "molten://time/clock"),
        (molten_wasm_policy_core::fabric::Operation::TelemetryEmit, "molten://telemetry/turn"),
    ];
    let mut live_responses = Vec::with_capacity(ops.len());
    for (idx, (operation, resource)) in ops.iter().enumerate() {
        let sequence = u64::try_from(idx).expect("seq");
        let payload = super::support::canonical_record(crate::codec::FieldLabel("req"), resource);
        let req = super::support::make_request(super::support::RequestSpec {
            fence,
            sequence,
            operation: *operation,
            resource,
            payload: &payload,
            timeout_ms: 250,
        });
        let super::super::adapter::HostcallOutcome::Completed {
            entry: _,
            response_bytes,
        } = session.invoke(&req).await.expect("live op succeeds")
        else {
            panic!("live healthy op must complete");
        };
        crate::bounded::push(&mut live_responses, (sequence, *operation, payload, response_bytes), ops.len(), "steps")
            .expect("bounded response list");
    }
    assert_eq!(log.reservations().len(), 6);
    assert_eq!(log.records().len(), 6);
    assert_offline_records_match(fence, limits, log.records(), &live_responses);
}

fn assert_offline_records_match(
    fence: molten_wasm_policy_core::fabric::session::Fence,
    limits: molten_wasm_policy_core::fabric::budget::Limits,
    records: Vec<super::super::ports::PersistedEffectRecord>,
    expected: &[(u64, molten_wasm_policy_core::fabric::Operation, Vec<u8>, Vec<u8>)],
) {
    let mut replay = super::super::replay::OfflineSession::new(fence, limits, records).expect("offline replay");
    assert_eq!(replay.environment().live_adapter_count, 0);
    assert_eq!(replay.environment().authority_grant_count, 0);
    for (sequence, operation, payload, expected_response) in expected {
        let step = replay
            .replay_step(&super::super::replay::StepInput {
                fence,
                sequence: *sequence,
                operation: *operation,
                request_bytes: payload.clone(),
            })
            .expect("offline step matches");
        let super::super::replay::StepOutcome::Completed {
            entry: _,
            response_bytes,
        } = step
        else {
            panic!("expected completed offline step");
        };
        assert_eq!(&response_bytes, expected_response, "byte-identical offline replay response");
    }
    replay.verify_complete().expect("all recorded steps consumed");
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.system_extension.fabric_component_execution]
#[tokio::test]
async fn wasmtime49_live_turn_replays_and_detects_tampered_log() {
    let fixture = super::support::Fixture::new(super::support::time_calling_bytes());
    let runtime = super::super::runtime::Executor::build(fixture.profile.clone()).expect("runtime");
    let fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: 1,
        incarnation: 0,
    };
    let limits = molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits();
    let ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("ledger");
    let log = std::sync::Arc::new(super::super::ports::InMemoryEffectLog::new());
    let host = std::sync::Arc::new(super::super::ports::InMemory::new("wasm-actor", 77_000));
    let session = super::super::adapter::HostSession::new(super::super::adapter::SessionConfig {
        active_fence: fence,
        budget: ledger,
        capabilities: super::support::full_capability_matrix(),
        effect_log: log.clone(),
        host_port: host,
        cancellation: super::super::adapter::CancellationOwner::new(),
    });
    let input_bytes =
        super::support::canonical_record(crate::codec::FieldLabel("fabric-turn-input"), "hello-wasmtime49");
    let live_out = runtime
        .execute_live(super::super::runtime::LiveTurnInput {
            source: fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::ActorTurn,
            input_bytes: &input_bytes,
            session,
        })
        .await
        .expect("live Wasmtime 49 fabric component turn passes");
    assert_eq!(live_out.output_bytes, input_bytes);
    assert!(!live_out.is_session_poisoned);
    assert_eq!(log.records().len(), 1, "component invoked aspen:fabric/time#logical-now once");

    let replay_session =
        super::super::replay::OfflineSession::new(fence, limits, log.records()).expect("offline replay");
    let replay_out = runtime
        .execute_offline_replay(super::super::runtime::OfflineReplayInput {
            source: fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::ActorTurn,
            input_bytes: &input_bytes,
            replay_session,
        })
        .await
        .expect("zero-adapter offline replay passes");
    assert_eq!(replay_out.output_bytes, live_out.output_bytes);
    assert_eq!(replay_out.output_ref, live_out.output_ref);

    let mut tampered_records = log.records();
    tampered_records[0].response_bytes =
        Some(super::support::canonical_record(crate::codec::FieldLabel("tampered-response"), "evil"));
    let tampered_replay =
        super::super::replay::OfflineSession::new(fence, limits, tampered_records).expect("tampered replay");
    let diff = runtime
        .execute_offline_replay(super::super::runtime::OfflineReplayInput {
            source: fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::ActorTurn,
            input_bytes: &input_bytes,
            replay_session: tampered_replay,
        })
        .await
        .expect_err("tampered effect log must halt at first_divergence");
    assert_eq!(diff.class, molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence);
    assert!(diff.detail.contains("first divergence at sequence 0 field outcome"), "detail: {}", diff.detail);
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[tokio::test]
async fn non_canonical_guest_output_is_denied_fail_closed() {
    let fixture = super::support::Fixture::new(super::super::super::tests::support::invalid_output_bytes());
    let runtime = super::super::runtime::Executor::build(fixture.profile.clone()).expect("runtime");
    let fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: 1,
        incarnation: 0,
    };
    let limits = molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits();
    let ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("ledger");
    let log = std::sync::Arc::new(super::super::ports::InMemoryEffectLog::new());
    let host = std::sync::Arc::new(super::super::ports::InMemory::new("invalid-out", 1));
    let session = super::super::adapter::HostSession::new(super::super::adapter::SessionConfig {
        active_fence: fence,
        budget: ledger,
        capabilities: super::support::full_capability_matrix(),
        effect_log: log,
        host_port: host,
        cancellation: super::super::adapter::CancellationOwner::new(),
    });
    let input_bytes = super::support::canonical_record(crate::codec::FieldLabel("fabric-input"), "valid");
    let err = runtime
        .execute_live(super::super::runtime::LiveTurnInput {
            source: fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::ActorTurn,
            input_bytes: &input_bytes,
            session,
        })
        .await
        .expect_err("non-canonical guest output must be denied");
    assert_eq!(err.class, molten_wasm_policy_core::fabric::DenialClass::NonCanonicalPayload);
}
