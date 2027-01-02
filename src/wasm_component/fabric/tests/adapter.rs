//! Planted negative and independent cancellation/poisoning tests for
//! `molten.wasm.component.fabric.v1`.
// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.system_extension.fabric_component_execution]

use super::super::ports::EffectLogPort;

// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.system_extension.fabric_component_execution]
#[tokio::test]
async fn never_ready_host_future_cancelled_within_independent_host_deadline() {
    let fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: 11,
        incarnation: 3,
    };
    let limits = molten_wasm_policy_core::fabric::budget::Tier::MicroCallback.limits();
    let ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("ledger");
    let log = std::sync::Arc::new(super::super::ports::InMemoryEffectLog::new());
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let port = std::sync::Arc::new(super::support::NeverReadyHostPort {
        invocations: std::sync::Arc::clone(&calls),
    });
    let mut session = super::super::adapter::HostSession::new(super::super::adapter::SessionConfig {
        active_fence: fence,
        budget: ledger,
        capabilities: super::support::full_capability_matrix(),
        effect_log: log.clone(),
        host_port: port,
        cancellation: super::super::adapter::CancellationOwner::new(),
    });
    let payload = super::support::canonical_record(crate::codec::FieldLabel("actor-call"), "never-ready");
    let req = super::support::make_request(super::support::RequestSpec {
        fence,
        sequence: 0,
        operation: molten_wasm_policy_core::fabric::Operation::ActorCall,
        resource: "molten://actor/stalled-peer",
        payload: &payload,
        timeout_ms: 40,
    });
    let outcome = tokio::time::timeout(std::time::Duration::from_secs(2), session.invoke(&req))
        .await
        .expect("independent host deadline must cancel never-ready future well before outer guard")
        .expect("deadline produces explicit Uncertain outcome");
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(session.is_poisoned(), "session must be poisoned after deadline cancellation");
    assert_eq!(log.reservations().len(), 1, "reservation persisted before effect");
    assert_eq!(log.records().len(), 1, "uncertain outcome persisted before return");
    assert_eq!(outcome, super::super::adapter::HostcallOutcome::Uncertain {
        entry: molten_wasm_policy_core::fabric::session::RecordedEffectEntry {
            fence,
            sequence: 0,
            operation: molten_wasm_policy_core::fabric::Operation::ActorCall,
            request_ref: req.declared_request_ref.clone(),
            outcome: molten_wasm_policy_core::fabric::session::HostcallOutcome::Uncertain {
                reason: molten_wasm_policy_core::fabric::session::PoisonReason::HostFutureDeadlineExceeded,
            },
        },
    });
    let retry = super::support::make_request(super::support::RequestSpec {
        fence,
        sequence: 1,
        operation: molten_wasm_policy_core::fabric::Operation::ActorCall,
        resource: "molten://actor/stalled-peer",
        payload: &payload,
        timeout_ms: 40,
    });
    let retry_err = session.invoke(&retry).await.expect_err("poisoned session blocks retry");
    assert_eq!(retry_err.class, molten_wasm_policy_core::fabric::DenialClass::SessionPoisoned);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "zero silent retry after deadline");
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.system_extension.fabric_component_execution]
#[tokio::test]
async fn lost_result_after_submission_poisons_session_and_projects_uncertain() {
    let fence = molten_wasm_policy_core::fabric::session::Fence {
        generation: 4,
        incarnation: 1,
    };
    let limits = molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits();
    let ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(limits).expect("ledger");
    let log = std::sync::Arc::new(super::super::ports::InMemoryEffectLog::new());
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let port = std::sync::Arc::new(super::support::LostResultHostPort {
        invocations: std::sync::Arc::clone(&calls),
    });
    let mut session = super::super::adapter::HostSession::new(super::super::adapter::SessionConfig {
        active_fence: fence,
        budget: ledger,
        capabilities: super::support::full_capability_matrix(),
        effect_log: log.clone(),
        host_port: port,
        cancellation: super::super::adapter::CancellationOwner::new(),
    });
    let payload = super::support::canonical_record(crate::codec::FieldLabel("actor-send"), "ping");
    let req = super::support::make_request(super::support::RequestSpec {
        fence,
        sequence: 0,
        operation: molten_wasm_policy_core::fabric::Operation::ActorSend,
        resource: "molten://actor/peer-b",
        payload: &payload,
        timeout_ms: 200,
    });
    let outcome = session.invoke(&req).await.expect("uncertain projected");
    assert!(matches!(outcome, super::super::adapter::HostcallOutcome::Uncertain {
        entry: molten_wasm_policy_core::fabric::session::RecordedEffectEntry {
            outcome: molten_wasm_policy_core::fabric::session::HostcallOutcome::Uncertain {
                reason: molten_wasm_policy_core::fabric::session::PoisonReason::LostResultAfterSubmission,
            },
            ..
        }
    }));
    assert!(session.is_poisoned());
    assert_eq!(log.reservations().len(), 1);
    assert_eq!(log.records().len(), 1);
    let retry = super::support::make_request(super::support::RequestSpec {
        fence,
        sequence: 1,
        operation: molten_wasm_policy_core::fabric::Operation::ActorSend,
        resource: "molten://actor/peer-b",
        payload: &payload,
        timeout_ms: 200,
    });
    assert_eq!(
        session.invoke(&retry).await.expect_err("no silent retry").class,
        molten_wasm_policy_core::fabric::DenialClass::SessionPoisoned
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "host port invoked only once");
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn ambient_wasi_import_and_loose_non_mantle_bytes_are_denied() {
    let profile = super::super::profile::supported().expect("fabric profile");
    let wasi_fixture = super::support::Fixture::new(super::support::ambient_wasi_bytes());
    let wasi_err = super::super::admission::admit_artifact(&profile, wasi_fixture.source())
        .expect_err("ambient WASI import must be denied");
    assert_eq!(wasi_err.class, molten_wasm_policy_core::fabric::DenialClass::AmbientWasiDenied);

    let loose_bytes = super::support::time_calling_bytes();
    let loose_err =
        super::super::admission::admit_artifact(&profile, super::super::admission::ArtifactSource::LooseBytes {
            component_bytes: &loose_bytes,
        })
        .expect_err("loose non-Mantle component bytes must be denied");
    assert_eq!(loose_err.class, molten_wasm_policy_core::fabric::DenialClass::InvalidEvidenceRef);
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.system_extension.fabric_component_execution]
#[tokio::test]
async fn ungranted_revoked_and_stale_generation_calls_deny_before_any_effect() {
    let fence_g = molten_wasm_policy_core::fabric::session::Fence {
        generation: 10,
        incarnation: 1,
    };
    let fence_g_plus_1 = molten_wasm_policy_core::fabric::session::Fence {
        generation: 11,
        incarnation: 1,
    };
    let mut caps = super::support::full_capability_matrix();
    assert!(caps.revoke(molten_wasm_policy_core::fabric::Operation::BlobPut));
    let ledger = molten_wasm_policy_core::fabric::budget::Ledger::new(
        molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits(),
    )
    .expect("ledger");
    let log = std::sync::Arc::new(super::super::ports::InMemoryEffectLog::new());
    let host = std::sync::Arc::new(super::super::ports::InMemory::new("ext-actor", 42_000));
    let mut session = super::super::adapter::HostSession::new(super::super::adapter::SessionConfig {
        active_fence: fence_g_plus_1,
        budget: ledger,
        capabilities: caps,
        effect_log: log.clone(),
        host_port: host,
        cancellation: super::super::adapter::CancellationOwner::new(),
    });
    let payload = super::support::canonical_record(crate::codec::FieldLabel("state-put"), "k1");
    let stale_req = super::support::make_request(super::support::RequestSpec {
        fence: fence_g,
        sequence: 0,
        operation: molten_wasm_policy_core::fabric::Operation::StatePut,
        resource: "molten://state/k1",
        payload: &payload,
        timeout_ms: 100,
    });
    assert_eq!(
        session.invoke(&stale_req).await.expect_err("stale generation fenced out").class,
        molten_wasm_policy_core::fabric::DenialClass::StaleFence
    );
    let revoked_req = super::support::make_request(super::support::RequestSpec {
        fence: fence_g_plus_1,
        sequence: 0,
        operation: molten_wasm_policy_core::fabric::Operation::BlobPut,
        resource: "molten://blob/item-1",
        payload: &payload,
        timeout_ms: 100,
    });
    assert_eq!(
        session.invoke(&revoked_req).await.expect_err("revoked grant denied").class,
        molten_wasm_policy_core::fabric::DenialClass::GrantRevoked
    );
    assert!(log.reservations().is_empty(), "pre-effect denials persist zero reservations");
    assert!(log.records().is_empty(), "pre-effect denials persist zero effect outcomes");
    assert!(!session.is_poisoned(), "pre-effect denial must not poison session");
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn effects_v1_remains_inactive() {
    let profile = super::super::profile::supported().expect("fabric.v1 profile valid");
    assert_eq!(profile.profile_id, molten_wasm_policy_core::fabric::PROFILE_ID);
    assert!(profile.execution_admitted);
    super::super::profile::verify_effects_v1_inactive().expect("effects.v1 must remain execution_admitted = false");
}
