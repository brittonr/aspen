use super::super::*;

pub(in super::super) const LOCAL_STALE_REGISTER_SEQUENCE: u64 = 1;
pub(in super::super) const BATCH_ENQUEUE_SEQUENCE: u64 = 1;
pub(in super::super) const BATCH_READ_SEQUENCE: u64 = 2;
pub(in super::super) const STALE_COMPARE_SEQUENCE: u64 = 3;
pub(in super::super) const BATCH_EXPECTED_RESULTS: usize = 2;

pub(in super::super) fn refs() -> (Vec<String>, Vec<String>, Vec<String>) {
    (vec![fixture_ref("auth")], vec![fixture_ref("resource")], vec![fixture_ref("policy")])
}

pub(in super::super) fn runtime() -> CoordinationRuntime {
    let manifest = coordination_fixture_manifest_value().expect("manifest");
    new_coordination_simulation_runtime(&manifest, CoordinationClock::fixture(0)).expect("runtime")
}

pub(in super::super) fn temp_root(label: &str) -> std::path::PathBuf {
    static TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("molten-{label}-{}-{id}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("remove stale temp root");
    }
    std::fs::create_dir_all(&root).expect("create temp root");
    root
}

pub(in super::super) struct Service(pub(in super::super) &'static str);
pub(in super::super) struct Op(pub(in super::super) &'static str);
pub(in super::super) struct Session<'a>(pub(in super::super) &'a str);

pub(in super::super) fn request(
    service: Service,
    operation: Op,
    key: &str,
    session: Session<'_>,
    sequence: u64,
    payload: Option<PackedValue>,
) -> PackedValue {
    let (a, r, p) = refs();
    let fixture_refs = ControlRefSlices {
        authority_refs: &a,
        resource_refs: &r,
        policy_refs: &p,
    };
    fixture_request(FixtureRequestInput {
        service: service.0,
        operation: operation.0,
        key,
        client_session: session.0,
        sequence,
        payload,
        refs: &fixture_refs,
    })
    .expect("request")
}

#[test]
fn coordination_rejects_malformed_content_refs() {
    let (authority_refs, resource_refs, policy_refs) = refs();
    for invalid in [
        "blake3:fixture",
        "blake3:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
        "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeg",
    ] {
        let error = coordination_service_manifest_value(&ControlServiceManifestInput {
            service_id: DEFAULT_COORDINATION_SERVICE_ID.to_string(),
            services: vec![SERVICE_LOCK.to_string(), SERVICE_QUEUE.to_string()],
            control_group_ref: invalid.to_string(),
            max_queue_items: DEFAULT_COORDINATION_QUEUE_CAPACITY,
            max_semaphore_holders: DEFAULT_COORDINATION_SEMAPHORE_CAPACITY,
            max_rate_acquisitions: DEFAULT_COORDINATION_RATE_LIMIT,
            barrier_parties: DEFAULT_COORDINATION_BARRIER_PARTIES,
            policy_refs: policy_refs.clone(),
            resource_refs: resource_refs.clone(),
        })
        .expect_err("malformed manifest ref denied");
        assert!(error.to_string().contains("canonical blake3 content ref"), "unexpected error: {error}");

        let request_error = coordination_request_value(&ControlRequestInput {
            service: SERVICE_LOCK.to_string(),
            operation: OP_ACQUIRE.to_string(),
            key: "resource:test".to_string(),
            client_session: "session-malformed".to_string(),
            operation_id_ref: invalid.to_string(),
            read_consistency_mode: READ_CONSISTENCY_LOCAL_COMMITTED.to_string(),
            payload: None,
            authority_refs: authority_refs.clone(),
            resource_refs: resource_refs.clone(),
            policy_refs: policy_refs.clone(),
        })
        .expect_err("malformed request ref denied");
        assert!(
            request_error.to_string().contains("canonical blake3 content ref"),
            "unexpected error: {request_error}"
        );
    }
}

#[test]
fn lock_acquire_release_stale_fencing_and_duplicate_are_receipted() {
    // r[verify molten.coordination_state_machine_proof.replay_transition_kind]
    // r[verify molten.coordination_state_machine_proof.transition_receipt_binding]
    let mut runtime = runtime();
    let acquire = request(Service(SERVICE_LOCK), Op(OP_ACQUIRE), "resource:test", Session("session-a"), 1, None);
    let first = apply_coordination_request(&mut runtime, &acquire).expect("acquire");
    assert_eq!(first.receipt.decision, "pass");
    assert_eq!(first.receipt.transition_kind, TRANSITION_KIND_ADVANCE);
    let token = first.token.as_ref().expect("token").token;
    assert_eq!(token, 1);
    assert_eq!(first.assertions.len(), 1);
    let duplicate = apply_coordination_request(&mut runtime, &acquire).expect("duplicate");
    assert_eq!(duplicate.receipt.decision, "pass");
    assert_ne!(duplicate.receipt.receipt_ref, first.receipt.receipt_ref);
    assert_eq!(duplicate.receipt.transition_kind, TRANSITION_KIND_DUPLICATE_REPLAY);
    assert_eq!(duplicate.receipt.prior_receipt_ref.as_deref(), Some(first.receipt.receipt_ref.as_str()));
    assert_eq!(duplicate.receipt.preserved_state_ref.as_deref(), Some(duplicate.state_snapshot.state_ref.as_str()));
    assert_eq!(runtime.state.next_fencing_token, 2);
    let parsed_acquire = parse_coordination_request(&acquire).expect("parse acquire");
    let conflicting = coordination_request_value(&ControlRequestInput {
        service: SERVICE_LOCK.to_string(),
        operation: OP_ACQUIRE.to_string(),
        key: "resource:conflict".to_string(),
        client_session: "session-b".to_string(),
        operation_id_ref: parsed_acquire.operation_id_ref,
        read_consistency_mode: READ_CONSISTENCY_LOCAL_COMMITTED.to_string(),
        payload: None,
        authority_refs: parsed_acquire.authority_refs,
        resource_refs: parsed_acquire.resource_refs,
        policy_refs: parsed_acquire.policy_refs,
    })
    .expect("conflicting duplicate request");
    let before_conflict = snapshot_from_state(&runtime.state).expect("before conflict").state_ref;
    let conflict = apply_coordination_request(&mut runtime, &conflicting).expect("conflicting duplicate");
    assert_eq!(conflict.receipt.decision, "deny");
    assert_eq!(conflict.receipt.transition_kind, TRANSITION_KIND_CONFLICTING_DUPLICATE);
    assert_eq!(snapshot_from_state(&runtime.state).expect("after conflict").state_ref, before_conflict);
    let stale = request(
        Service(SERVICE_LOCK),
        Op(OP_RELEASE),
        "resource:test",
        Session("session-a"),
        2,
        Some(record("token", vec![u64_value(0)])),
    );
    let stale = apply_coordination_request(&mut runtime, &stale).expect("stale deny");
    assert_eq!(stale.receipt.decision, "deny");
    assert!(stale.receipt.diagnostics.join(";").contains("stale fencing token"));
    let release = request(
        Service(SERVICE_LOCK),
        Op(OP_RELEASE),
        "resource:test",
        Session("session-a"),
        3,
        Some(record("token", vec![u64_value(token)])),
    );
    let release = apply_coordination_request(&mut runtime, &release).expect("release");
    assert_eq!(release.receipt.decision, "pass");
    assert!(runtime.state.locks.is_empty());
}

#[test]
fn queue_fifo_duplicate_overflow_and_resource_denial_are_receipted() {
    // r[verify molten.coordination_state_machine_proof.replay_transition_kind]
    // r[verify molten.coordination_state_machine_proof.transition_matrix_tests]
    let mut coord_runtime = runtime();
    let enq = |k: &str, s: &str, seq: u64, v: &str| {
        request(Service(SERVICE_QUEUE), Op(OP_ENQUEUE), k, Session(s), seq, Some(record("item", vec![string(v)])))
    };
    let one = enq("queue:test", "producer", 1, "one");
    let two = enq("queue:test", "producer", 2, "two");
    let first = apply_coordination_request(&mut coord_runtime, &one).expect("enqueue one");
    let duplicate = apply_coordination_request(&mut coord_runtime, &one).expect("duplicate one");
    assert_eq!(duplicate.receipt.transition_kind, TRANSITION_KIND_DUPLICATE_REPLAY);
    assert_eq!(duplicate.receipt.prior_receipt_ref.as_deref(), Some(first.receipt.receipt_ref.as_str()));
    apply_coordination_request(&mut coord_runtime, &two).expect("enqueue two");
    let dequeue = request(Service(SERVICE_QUEUE), Op(OP_DEQUEUE), "queue:test", Session("consumer"), 3, None);
    let dequeue = apply_coordination_request(&mut coord_runtime, &dequeue).expect("dequeue");
    assert_eq!(dequeue.receipt.decision, "pass");
    assert_eq!(coord_runtime.state.queues.get("queue:test").expect("queue")[0], "two");

    let mut small = runtime();
    small.manifest.max_queue_items = 1;
    apply_coordination_request(&mut small, &enq("queue:small", "p", 1, "a")).expect("first");
    let overflow = apply_coordination_request(&mut small, &enq("queue:small", "p", 2, "b")).expect("overflow");
    assert_eq!(overflow.receipt.decision, "deny");
    assert!(overflow.receipt.diagnostics.join(";").contains("queue overflow"));

    let (auth, _resources, policies) = refs();
    let empty_resources = Vec::new();
    let denied_refs = ControlRefSlices {
        authority_refs: &auth,
        resource_refs: &empty_resources,
        policy_refs: &policies,
    };
    let denied = fixture_request(FixtureRequestInput {
        service: SERVICE_QUEUE,
        operation: OP_ENQUEUE,
        key: "queue:deny",
        client_session: "p",
        sequence: 9,
        payload: Some(record("item", vec![string("x")])),
        refs: &denied_refs,
    })
    .expect("request");
    let denied = apply_coordination_request(&mut small, &denied).expect("resource deny");
    assert_eq!(denied.receipt.decision, "deny");
    assert!(denied.receipt.diagnostics.join(";").contains("missing resource"));
}

#[test]
fn service_registry_updates_and_local_committed_reads_are_control_plane_bound() {
    let mut runtime = runtime();
    let endpoint = fixture_ref("endpoint");
    let evidence = fixture_ref("evidence");
    let register = request(
        Service(SERVICE_REGISTRY),
        Op(OP_REGISTER),
        "svc:coord",
        Session("registrar"),
        1,
        Some(record("endpoint", vec![string(&endpoint), string(&evidence)])),
    );
    let register = apply_coordination_request(&mut runtime, &register).expect("register");
    assert_eq!(register.receipt.decision, "pass");
    assert!(register.receipt.raft_receipt_ref.is_some());
    let read = request(Service(SERVICE_REGISTRY), Op(OP_READ), "svc:coord", Session("reader"), 2, None);
    let read = apply_coordination_request(&mut runtime, &read).expect("read");
    assert_eq!(read.receipt.decision, "pass");
    assert!(read.raft_read_receipt.is_some());
    assert_eq!(read.assertions.len(), 1);
    let assertion_text = to_text(&read.assertions[0].value).expect("assertion text");
    assert!(assertion_text.contains(&endpoint));
    assert!(assertion_text.contains("engine-currentness"));
    assert!(assertion_text.contains("engine-epoch"));
    assert!(to_text(&read.receipt.value).expect("receipt text").contains("normalized-consensus-evidence"));
}

#[test]
fn coordination_engine_epoch_gate_denies_stale_or_inactive_consensus_evidence() {
    // r[verify molten.coordination.engine_agnostic_evidence]
    // r[verify molten.coordination.engine_switchover_gates]
    let stale = coordination_engine_epoch_admission(&crate::quorum::ConsensusEngineEpochGateInput {
        operation: OP_RELEASE.to_string(),
        active_profile: crate::quorum::CONSENSUS_PROFILE_RAFT.to_string(),
        active_engine_epoch: crate::quorum::INITIAL_CONSENSUS_ENGINE_EPOCH.saturating_add(1),
        presented_profile: crate::quorum::CONSENSUS_PROFILE_RAFT.to_string(),
        presented_engine_epoch: crate::quorum::INITIAL_CONSENSUS_ENGINE_EPOCH,
        activation_receipt_ref: Some(fixture_ref("activation")),
    })
    .expect("stale epoch gate");
    assert_eq!(stale.decision, "deny");
    assert!(stale.diagnostics.join(";").contains("stale engine epoch"));

    let inactive = coordination_engine_epoch_admission(&crate::quorum::ConsensusEngineEpochGateInput {
        operation: OP_READ.to_string(),
        active_profile: crate::quorum::CONSENSUS_PROFILE_RAFT.to_string(),
        active_engine_epoch: crate::quorum::INITIAL_CONSENSUS_ENGINE_EPOCH,
        presented_profile: crate::quorum::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_string(),
        presented_engine_epoch: crate::quorum::INITIAL_CONSENSUS_ENGINE_EPOCH.saturating_add(1),
        activation_receipt_ref: None,
    })
    .expect("inactive epoch gate");
    assert_eq!(inactive.decision, "deny");
    assert!(inactive.diagnostics.join(";").contains("inactive consensus engine profile"));
    assert!(inactive.diagnostics.join(";").contains("not activated"));
}
