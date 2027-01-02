//! Live compiled-guest positive and planted negative integration suite for
//! `molten.wasm.component.fabric.v1`, recording structured verification receipts.
// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.wasm_component.official_aspen_sdk]
// r[verify molten.system_extension.fabric_component_execution]

use super::super::ports::EffectLogPort;

fn build_live_session(
    fence: molten_wasm_policy_core::fabric::session::Fence,
    limits: molten_wasm_policy_core::fabric::budget::Limits,
    actor_id: &str,
) -> (super::super::adapter::HostSession, std::sync::Arc<super::super::ports::InMemoryEffectLog>) {
    let log = std::sync::Arc::new(super::super::ports::InMemoryEffectLog::new());
    let host = std::sync::Arc::new(super::super::ports::InMemory::new(actor_id, 42_000));
    let session = super::super::adapter::HostSession::new(super::super::adapter::SessionConfig {
        active_fence: fence,
        budget: molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("ledger"),
        capabilities: super::support::full_capability_matrix(),
        effect_log: log.clone(),
        host_port: host,
        cancellation: super::super::adapter::CancellationOwner::new(),
    });
    (session, log)
}

#[test]
fn reference_aspen_actor_sdk_example_is_under_50_loc_and_covers_all_six_interfaces() {
    let src = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/aspen-actor-sdk/src/lib.rs"));
    let line_count = src.lines().count();
    assert!(line_count < 50, "examples/aspen-actor-sdk/src/lib.rs must stay < 50 LOC, found {line_count}");
    for iface in ["dataspace", "actor", "state", "blob", "time", "telemetry"] {
        assert!(src.contains(iface), "reference actor must exercise interface {iface}");
    }
}

#[tokio::test]
async fn live_compiled_six_interface_guest_replays_offline_and_pinpoints_tampered_divergence() {
    let fixture = super::support::Fixture::new(super::livefixtures::all_six_interfaces_module_bytes());
    let runtime = super::super::runtime::Executor::build(fixture.profile.clone()).expect("runtime");
    let fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: 7,
        incarnation: 2,
    };
    let limits = molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits();
    let (session, log) = build_live_session(fence, limits, "actor:reference-counter");
    let input_bytes = super::support::canonical_record(crate::codec::FieldLabel("counter-turn"), "delta:5");
    let live_out = runtime
        .execute_live(super::super::runtime::LiveTurnInput {
            source: fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::ActorTurn,
            input_bytes: &input_bytes,
            session,
        })
        .await
        .expect("live six-interface compiled component must succeed");

    assert_eq!(live_out.output_bytes, input_bytes);
    assert!(!live_out.is_session_poisoned);
    assert_eq!(log.reservations().len(), 6);
    assert_eq!(log.records().len(), 6);
    assert_offline_replay_and_divergence(ReplayCheckCtx {
        runtime: &runtime,
        fixture: &fixture,
        fence,
        limits,
        input_bytes: &input_bytes,
        live_out: &live_out,
        records: log.records(),
    })
    .await;
}

struct ReplayCheckCtx<'a> {
    runtime: &'a super::super::runtime::Executor,
    fixture: &'a super::support::Fixture,
    fence: molten_wasm_policy_core::fabric::session::Fence,
    limits: molten_wasm_policy_core::fabric::budget::Limits,
    input_bytes: &'a [u8],
    live_out: &'a super::super::runtime::TurnOutput,
    records: Vec<super::super::ports::PersistedEffectRecord>,
}

async fn assert_offline_replay_and_divergence(ctx: ReplayCheckCtx<'_>) {
    let replay_session =
        super::super::replay::OfflineSession::new(ctx.fence, ctx.limits, ctx.records.clone()).expect("offline");
    assert_eq!(replay_session.environment().live_adapter_count, 0);
    assert_eq!(replay_session.environment().authority_grant_count, 0);
    let replay_out = ctx
        .runtime
        .execute_offline_replay(super::super::runtime::OfflineReplayInput {
            source: ctx.fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::ActorTurn,
            input_bytes: ctx.input_bytes,
            replay_session,
        })
        .await
        .expect("offline replay must match bit-identically");
    assert_eq!(replay_out.output_bytes, ctx.live_out.output_bytes);
    assert_eq!(replay_out.output_ref, ctx.live_out.output_ref);

    let mut tampered = ctx.records;
    tampered[3].response_bytes =
        Some(super::support::canonical_record(crate::codec::FieldLabel("tampered-blob"), "forged"));
    let tampered_replay = super::super::replay::OfflineSession::new(ctx.fence, ctx.limits, tampered).expect("tampered");
    let divergence = ctx
        .runtime
        .execute_offline_replay(super::super::runtime::OfflineReplayInput {
            source: ctx.fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::ActorTurn,
            input_bytes: ctx.input_bytes,
            replay_session: tampered_replay,
        })
        .await
        .expect_err("tampered effect log must halt at first_divergence");
    assert_eq!(divergence.class, molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence);
    assert!(divergence.detail.contains("first divergence at sequence 3"), "detail: {}", divergence.detail);

    let receipt = super::livefixtures::LiveVerificationReceipt::record(super::livefixtures::LiveVerificationInput {
        scenario: "c4-six-interface-live-and-offline-replay",
        initial_state: format!("component={} records=6", ctx.live_out.component_ref),
        planted_fault: "tampered-effect-seq-3",
        pass_predicate: "bit-identical-offline-replay-and-exact-first-divergence-at-seq-3",
        is_passed: true,
    });
    assert!(receipt.is_passed);
    assert!(receipt.retained_receipt_ref.starts_with("blake3:"));
}

#[tokio::test]
async fn live_planted_negatives_fuel_exhaustion_hostcall_cap_wasi_and_loose_bytes() {
    let burn_fixture = super::support::Fixture::new(super::livefixtures::fuel_burning_module_bytes());
    let runtime = super::super::runtime::Executor::build(burn_fixture.profile.clone()).expect("runtime");
    let fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: 9,
        incarnation: 1,
    };
    let micro_limits = molten_wasm_policy_core::fabric::budget::Tier::MicroCallback.limits();
    let (session, _) = build_live_session(fence, micro_limits, "actor:spin");
    let input = super::support::canonical_record(crate::codec::FieldLabel("spin"), "loop");
    let fuel_err = runtime
        .execute_live(super::super::runtime::LiveTurnInput {
            source: burn_fixture.source(),
            tier: molten_wasm_policy_core::fabric::budget::Tier::MicroCallback,
            input_bytes: &input,
            session,
        })
        .await
        .expect_err("infinite loop guest must exhaust fuel");
    assert_eq!(fuel_err.class, molten_wasm_policy_core::fabric::DenialClass::FuelExhausted);

    assert_hostcall_cap_and_admission_denials(fence, micro_limits, &input).await;
}

async fn assert_hostcall_cap_and_admission_denials(
    fence: molten_wasm_policy_core::fabric::session::Fence,
    mut tight_limits: molten_wasm_policy_core::fabric::budget::Limits,
    input: &[u8],
) {
    tight_limits.max_hostcalls_per_turn = 1;
    let (mut capped_session, tight_log) = build_live_session(fence, tight_limits, "actor:capped");
    let req0 = super::support::make_request(super::support::RequestSpec {
        fence,
        sequence: 0,
        operation: molten_wasm_policy_core::fabric::Operation::StatePut,
        resource: "molten://state/k0",
        payload: input,
        timeout_ms: 100,
    });
    assert!(capped_session.invoke(&req0).await.is_ok());
    let req1 = super::support::make_request(super::support::RequestSpec {
        fence,
        sequence: 1,
        operation: molten_wasm_policy_core::fabric::Operation::StatePut,
        resource: "molten://state/k1",
        payload: input,
        timeout_ms: 100,
    });
    assert_eq!(
        capped_session.invoke(&req1).await.expect_err("2nd hostcall exceeds cap").class,
        molten_wasm_policy_core::fabric::DenialClass::HostcallCountExceeded
    );
    assert_eq!(tight_log.reservations().len(), 1);

    let profile = super::super::profile::supported().expect("fabric profile");
    let wasi_fixture = super::support::Fixture::new(super::support::ambient_wasi_bytes());
    assert_eq!(
        super::super::admission::admit_artifact(&profile, wasi_fixture.source())
            .expect_err("ambient WASI denied")
            .class,
        molten_wasm_policy_core::fabric::DenialClass::AmbientWasiDenied
    );
    let loose_bytes = super::livefixtures::all_six_interfaces_module_bytes();
    assert_eq!(
        super::super::admission::admit_artifact(&profile, super::super::admission::ArtifactSource::LooseBytes {
            component_bytes: &loose_bytes,
        })
        .expect_err("loose bytes denied")
        .class,
        molten_wasm_policy_core::fabric::DenialClass::InvalidEvidenceRef
    );
    let receipt = super::livefixtures::LiveVerificationReceipt::record(super::livefixtures::LiveVerificationInput {
        scenario: "c4-fuel-cap-wasi-loose-denials",
        initial_state: "tier=micro-callback max_hostcalls_per_turn=1".to_string(),
        planted_fault: "infinite-loop-hostcall-cap-wasi-loose-bytes",
        pass_predicate: "all-planted-negatives-denied-fail-closed",
        is_passed: true,
    });
    assert!(receipt.is_passed);
    assert!(receipt.retained_receipt_ref.starts_with("blake3:"));
}
