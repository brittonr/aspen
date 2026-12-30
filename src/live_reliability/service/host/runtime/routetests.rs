//! A follower's forward route and the advisory leader an unchallenged probe reports, checked
//! without a live replica.

const ENDPOINTS: [&str; 3] = ["127.0.0.1:7201", "127.0.0.1:7202", "127.0.0.1:7203"];
const NODES: [&str; 3] = ["node-a", "node-b", "node-c"];

fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn profile() -> super::super::super::super::profile::Register {
    serde_json::from_value(serde_json::json!({"schema":"molten.live-register-profile.v1","group":"group",
        "service":"registry","keys":["key"],"initial_value":null,"values":[1,2],"generator_ref":reference("generator"),
        "adapter_ref":reference("adapter"),"model_ref":reference("model"),"outcome_ref":reference("outcome"),
        "seed":0,"read_weight":1,"write_weight":1,"clients":["public-client"],"endpoints":ENDPOINTS,
        "concurrency":1,"operations":8,"control_operations":2,"consistency_model":"register",
        "recovery":{"timeout_ms":1000,"stable_membership_observations":1,"require_all_endpoint_reads":true},
        "evidence":{"max_attempts_per_operation":3,"max_events":64,"max_uncertain":4,"max_bytes":1048576,
        "checker_states":1000,"checker_branches":1000,"checker_memo_bytes":4096,"checker_reductions":10}}))
    .expect("register profile")
}

/// Node B's admission: a follower of the three-voter cohort.
fn follower() -> super::HostAdmission {
    super::HostAdmission {
        run_id: "route-run".into(),
        endpoint: ENDPOINTS[1].parse().expect("local endpoint"),
        max_connections: 4,
        peers: NODES
            .iter()
            .zip(ENDPOINTS)
            .map(|(node, endpoint)| ((*node).to_owned(), endpoint.parse().expect("peer endpoint")))
            .collect(),
        profile: profile(),
    }
}

fn request(
    phase: super::super::super::super::protocol::Phase,
    operation: Option<serde_json::Value>,
) -> super::super::super::super::protocol::Request {
    super::super::super::super::protocol::Request {
        schema: super::super::super::super::protocol::SCHEMA.into(),
        phase,
        run_id: "route-run".into(),
        endpoint: ENDPOINTS[1].into(),
        operation,
        deadline_ms: 1_000,
        profile: Some(profile()),
        authorization: None,
        probe: None,
    }
}

// r[verify molten.consensus.reliability_pre_effect_routing]
#[test]
fn follower_without_a_current_leader_denies_before_any_effect() {
    let admission = follower();
    let write = request(
        super::super::super::super::protocol::Phase::Invoke,
        Some(serde_json::json!({"id":"write-1","attempt_id":"write-1:attempt:0","process":"public-client",
            "object_key":"key","function":"write","value":{"type":"integer","value":1}})),
    );
    for (leader, expected) in [
        (None, super::super::super::super::protocol::LEADER_NOT_OBSERVED),
        (Some("node-x"), super::super::super::super::protocol::LEADER_NOT_OBSERVED),
        (Some("node-b"), super::super::super::super::protocol::LEADER_NOT_CURRENT),
    ] {
        let response = super::leader_route(&admission, leader, &write).expect_err("no leader to forward to");
        assert_eq!(response.diagnostic.as_deref(), Some(expected), "{leader:?}");
        assert_eq!(response.outcome, super::super::super::super::protocol::Outcome::Fail);
        assert!(super::super::super::super::protocol::is_routing_denial(&response), "{leader:?}");
        let validated =
            super::super::super::super::protocol::validate_response(&write, *response).expect("conformant denial");
        assert_eq!(validated.attempt_id.as_deref(), Some("write-1:attempt:0"));
    }
    let route = |leader| super::leader_route(&admission, Some(leader), &write).expect("leader endpoint");
    assert_eq!(route("node-a"), ENDPOINTS[0].parse().expect("endpoint"));
    assert_eq!(route("node-c"), ENDPOINTS[2].parse().expect("endpoint"));
}

/// How long the peer that drops its connection waits for the forward to connect: ten times the
/// forward's own 1 s deadline.
const ACCEPT_BOUND: std::time::Duration = std::time::Duration::from_secs(10);
const ACCEPT_POLL: std::time::Duration = std::time::Duration::from_millis(5);

/// Accept one connection on `listener` and drop it at once; `false` when none arrived within
/// `ACCEPT_BOUND`, so a forward that never connects fails the test instead of hanging it.
fn accept_and_drop(listener: &std::net::TcpListener) -> std::io::Result<bool> {
    listener.set_nonblocking(true)?;
    let deadline = std::time::Instant::now() + ACCEPT_BOUND;
    while std::time::Instant::now() < deadline {
        match listener.accept() {
            Ok(_connection) => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(ACCEPT_POLL),
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

// r[verify molten.consensus.reliability_pre_effect_routing]
// r[verify molten.testing.claimed_loopback_addresses]
#[test]
fn a_forward_whose_connection_never_opened_is_denied_and_a_lost_one_stays_uncertain() {
    // A claimed port with a bound socket that never listens: no other socket can take it, so every
    // connection to it is refused for the whole test.
    let closed = crate::test_loopback::closed_address(std::net::Ipv4Addr::LOCALHOST).expect("closed address");
    let unreachable = closed.address;
    let refused = std::net::TcpStream::connect(unreachable).expect_err("nothing listens");
    assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused, "{refused}");
    let dropping = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let lost = dropping.local_addr().expect("address");
    let server = std::thread::spawn(move || accept_and_drop(&dropping));
    let read = |target: std::net::SocketAddr| {
        let mut forwarded = request(
            super::super::super::super::protocol::Phase::Invoke,
            Some(serde_json::json!({"id":"read-1","process":"public-client","object_key":"key","function":"read"})),
        );
        let mut profile = profile();
        profile.endpoints = vec![target.to_string(), ENDPOINTS[1].to_owned(), ENDPOINTS[2].to_owned()];
        forwarded.profile = Some(profile);
        super::super::super::super::client::forward_at(&forwarded, target)
    };
    let denied = read(unreachable);
    assert!(super::super::super::super::protocol::is_routing_denial(&denied), "{denied:?}");
    assert_eq!(denied.diagnostic.as_deref(), Some(super::super::super::super::protocol::LEADER_UNREACHABLE));
    let uncertain = read(lost);
    let has_connected = server.join().expect("server thread").expect("accept");
    assert!(has_connected, "the forward never connected to the lost peer within {ACCEPT_BOUND:?}: {uncertain:?}");
    assert_eq!(uncertain.outcome, super::super::super::super::protocol::Outcome::Info, "{uncertain:?}");
    assert!(!uncertain.pre_effect_denial);
}

fn state(leader: Option<&str>) -> crate::fabric_consistency::raft::ReplicaState {
    let group = crate::fabric_consistency::raft::tests::active_group();
    let mut state = crate::fabric_consistency::raft::tests::started_state(&group, "node-b");
    state.leader_id = leader.map(str::to_owned);
    state
}

fn probed(
    request: &super::super::super::super::protocol::Request,
    state: &crate::fabric_consistency::raft::ReplicaState,
) -> super::super::super::super::protocol::Response {
    rebuilt(request, state, None)
}

fn rebuilt(
    request: &super::super::super::super::protocol::Request,
    state: &crate::fabric_consistency::raft::ReplicaState,
    rebuild: Option<super::super::super::super::protocol::RebuildStatus>,
) -> super::super::super::super::protocol::Response {
    let answered = super::super::super::super::protocol::response(
        request,
        super::super::super::super::protocol::Outcome::Ok,
        serde_json::Value::Null,
        None,
    );
    super::super::super::runner::probe::advised(answered, request, state, rebuild)
}

// r[verify molten.consensus.reliability_probe_leader]
#[test]
fn only_an_unchallenged_probe_carries_the_observed_leader() {
    let unchallenged = request(super::super::super::super::protocol::Phase::Probe, None);
    let led = state(Some("node-a"));
    let response = probed(&unchallenged, &led);
    assert_eq!(response.fence_term, Some(led.current_term));
    assert_eq!(response.leader_id.as_deref(), Some("node-a"));
    assert_eq!(probed(&unchallenged, &state(None)).leader_id, None, "no leader observed yet");
    let mut challenged = unchallenged.clone();
    challenged.probe = Some(super::super::super::super::authority::Challenge {
        nonce: [7; 32],
        node_id: "node-b".into(),
        endpoint: ENDPOINTS[1].into(),
        source_binding_ref: reference("source-binding"),
        startup_ref: reference("startup"),
        health_ref: reference("health"),
    });
    let response = probed(&challenged, &led);
    assert_eq!((response.fence_term, response.leader_id), (None, None));
}

// r[verify molten.consensus.reliability_probe_leader]
#[test]
fn a_response_without_a_leader_still_parses_and_one_with_it_round_trips() {
    let earlier = serde_json::json!({"schema":"onixos.live-client.v1","run_id":"route-run","endpoint":ENDPOINTS[1],
        "outcome":"ok","value":null,"pre_effect_denial":false,"fence_term":3});
    let parsed: super::super::super::super::protocol::Response =
        serde_json::from_value(earlier).expect("earlier response");
    assert_eq!((parsed.fence_term, parsed.leader_id.as_deref()), (Some(3), None));
    let encoded = serde_json::to_value(&parsed).expect("encoded");
    assert!(encoded.get("leader_id").is_none(), "an absent leader is not serialized: {encoded}");
    let probe = request(super::super::super::super::protocol::Phase::Probe, None);
    let response = probed(&probe, &state(Some("node-c")));
    let wire = serde_json::to_string(&response).expect("wire");
    let decoded: super::super::super::super::protocol::Response = serde_json::from_str(&wire).expect("decoded");
    assert_eq!(decoded, response);
    assert_eq!(decoded.leader_id.as_deref(), Some("node-c"));
}

// r[verify molten.consensus.reliability_probe_rebuild]
#[test]
fn only_an_unchallenged_probe_reports_the_process_rebuild() {
    type Status = super::super::super::super::protocol::RebuildStatus;
    let unchallenged = request(super::super::super::super::protocol::Phase::Probe, None);
    let rebuilding = rebuilt(&unchallenged, &state(None), Some(Status::Rebuilding));
    assert_eq!(rebuilding.rebuild, Some(Status::Rebuilding));
    let wire = serde_json::to_value(&rebuilding).expect("wire");
    assert_eq!(wire["rebuild"], "rebuilding");
    let decoded: super::super::super::super::protocol::Response = serde_json::from_value(wire).expect("decoded");
    assert_eq!(decoded, rebuilding);
    let voter = serde_json::to_value(probed(&unchallenged, &state(None))).expect("voter");
    assert!(voter.get("rebuild").is_none(), "a process that never rebuilt reports nothing: {voter}");
    let mut challenged = unchallenged;
    challenged.probe = Some(super::super::super::super::authority::Challenge {
        nonce: [7; 32],
        node_id: "node-b".into(),
        endpoint: ENDPOINTS[1].into(),
        source_binding_ref: reference("source-binding"),
        startup_ref: reference("startup"),
        health_ref: reference("health"),
    });
    assert_eq!(rebuilt(&challenged, &state(None), Some(Status::Rebuilt)).rebuild, None);
}

// r[verify molten.consensus.reliability_probe_rebuild]
#[test]
fn a_process_reports_rebuilding_while_it_rebuilds_and_rebuilt_for_the_rest_of_its_life() {
    type Status = super::super::super::super::protocol::RebuildStatus;
    let advance = super::super::super::runner::probe::advance;
    assert_eq!(advance(None, Some(false)), None, "a voter start reports no rebuild");
    let started = advance(None, Some(true));
    assert_eq!(started, Some(Status::Rebuilding));
    assert_eq!(advance(started, None), started, "unreadable health keeps the status");
    let admitted = advance(started, Some(false));
    assert_eq!(admitted, Some(Status::Rebuilt));
    assert_eq!(advance(admitted, Some(false)), admitted, "a finished rebuild stays reported");
    assert_eq!(advance(admitted, Some(true)), started, "a detected rebuild reports rebuilding again");
    assert_eq!(advance(None, None), None);
}
