//! Guest cohort input admission tests and the shared fixture cohort.

use super::*;

#[path = "tests/launchtests.rs"]
mod launchtests;
#[path = "tests/recordtests.rs"]
mod recordtests;

fn labelled(label: &'static str, value: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record(label, vec![crate::preserves_rail::string(
        value,
    )]))
    .expect("fixture ref")
}

/// The ChaosControl protocol profile of the three-guest fixture cohort (guest ids 0, 1, 2).
pub(crate) fn fixture_protocol() -> chaoscontrol_smr::observation::ProtocolProfile {
    let reference = |value: &str| labelled("molten-chaoscontrol-guest-fixture-v1", value);
    chaoscontrol_smr::observation::ProtocolProfile {
        schema: chaoscontrol_smr::observation::PROFILE_SCHEMA.into(),
        protocol_ref: reference("protocol"),
        projection_schema_ref: reference("projection-schema"),
        boundary_schema_ref: reference("boundary-schema"),
        oracle_adapter_ref: reference("adapter"),
        independent_oracle_ref: reference("oracle"),
        novelty_selection_ref: reference("selection"),
        participants: (0..3_u32)
            .map(|guest_id| chaoscontrol_smr::observation::Participant {
                participant_ref: reference(&format!("participant-{guest_id}")),
                producer_ref: reference(&format!("producer-{guest_id}")),
                guest_id,
                generation: GUEST_GENERATION,
            })
            .collect(),
        bounds: chaoscontrol_smr::observation::Bounds {
            records: 64,
            record_bytes: 8_192,
            total_bytes: 262_144,
            boundaries: 16,
            cohort_backlog: 8,
            oracle_work: 64,
        },
        marker_policy: chaoscontrol_smr::observation::MarkerPolicy::Disabled,
        non_claims: chaoscontrol_smr::observation::NON_CLAIMS.iter().map(|claim| (*claim).into()).collect(),
    }
}

pub(crate) fn fixture_workload() -> chaoscontrol_smr::SmrWorkloadProfile {
    chaoscontrol_smr::SmrWorkloadProfile {
        schema: chaoscontrol_smr::PROFILE_SCHEMA.into(),
        profile_id: "molten-chaoscontrol-guest-fixture-v1".into(),
        initial_state_ref: guest_initial_state_ref().expect("initial state"),
        observation_mode: chaoscontrol_smr::ObservationMode::Lossless,
        bounds: chaoscontrol_smr::WorkloadBounds {
            maximum_commands: 8,
            maximum_command_bytes: 2_048,
            maximum_clients: 3,
            maximum_concurrency: 3,
            maximum_virtual_progress: 100,
            maximum_trace_events: 64,
            maximum_fault_actions: 8,
            maximum_replay_events: 64,
            maximum_evidence_bytes: 1_048_576,
            maximum_reduction_attempts: 8,
        },
        liveness: chaoscontrol_smr::LivenessProfile {
            profile_id: "molten-chaoscontrol-guest-progress".into(),
            required_progress: 1,
            virtual_progress_horizon: 16,
        },
    }
}

/// A complete admitted cohort input whose members bind `addresses` in node order.
pub(crate) fn fixture_input(addresses: [std::net::SocketAddr; 3]) -> GuestInput {
    let members = crate::fabric_simulation::bounded_client::CLIENT_PARTICIPANTS
        .into_iter()
        .zip(addresses)
        .zip([0x11_u8, 0x22, 0x33])
        .zip(0_u32..)
        .map(|(((node_id, address), key_byte), guest_id)| GuestMember {
            node_id: node_id.to_string(),
            guest_id,
            address: address.to_string(),
            secret_key: hex::encode([key_byte; 32]),
        })
        .collect();
    GuestInput {
        schema: GUEST_INPUT_SCHEMA.into(),
        profile: crate::fabric_simulation::bounded_client::GUEST_PROFILE.into(),
        key_profile: GUEST_KEY_PROFILE.into(),
        members,
        client: "node-a".into(),
        requests: vec!["guest-request-1".into(), "guest-request-2".into()],
        tick_millis: 200,
        run_millis: 12_000,
        protocol: fixture_protocol(),
        workload: fixture_workload(),
    }
}

fn guest_addresses() -> [std::net::SocketAddr; 3] {
    [1_u8, 2, 3].map(|host| std::net::SocketAddr::from(([10, 0, 0, host], 7_400)))
}

fn encoded(input: &GuestInput) -> Vec<u8> {
    serde_json::to_vec(input).expect("input JSON")
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn fixture_cohort_input_admits_and_round_trips() {
    let input = fixture_input(guest_addresses());
    let decoded = decode_guest_input(&encoded(&input)).expect("admitted input");
    assert_eq!(decoded, input);
    assert_eq!(decoded.member_for_guest(1).expect("member").node_id, "node-b");
    assert!(decoded.member_for_guest(3).is_err());
    let input_ref = decoded.input_ref().expect("input ref");
    crate::preserves_rail::validate_content_ref(&input_ref).expect("input ref shape");
    let mut rekeyed = decoded.clone();
    rekeyed.members[2].secret_key = hex::encode([0x44_u8; 32]);
    assert_ne!(rekeyed.input_ref().expect("rekeyed ref"), input_ref);
    assert_ne!(member_dialer_secret(&decoded.members[0]).expect("dialer"), [0x11_u8; 32]);
}

fn assert_denied(mutate: impl FnOnce(&mut GuestInput), expected: &str) {
    let mut input = fixture_input(guest_addresses());
    mutate(&mut input);
    let error = decode_guest_input(&encoded(&input)).expect_err("mutated input must deny").to_string();
    assert!(error.contains(expected), "{expected}: {error}");
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn cohort_input_denies_membership_address_and_key_violations() {
    assert_denied(|input| input.schema = "molten.chaoscontrol-guest.v0".into(), "unsupported schema");
    assert_denied(|input| input.key_profile = "operator".into(), "unsupported schema");
    assert_denied(|input| input.members.swap(0, 1), "exactly the three");
    assert_denied(|input| input.members.truncate(2), "exactly the three");
    assert_denied(|input| input.members[1].guest_id = 0, "guest ids");
    assert_denied(|input| input.members[1].guest_id = MAX_GUEST_ID + 1, "guest ids");
    assert_denied(|input| input.members[0].address = "0.0.0.0:7400".into(), "unspecified");
    assert_denied(|input| input.members[0].address = "224.0.0.1:7400".into(), "multicast");
    assert_denied(|input| input.members[0].address = "10.0.0.1:0".into(), "explicit port");
    assert_denied(|input| input.members[0].address = "node-a:7400".into(), "IP:PORT");
    assert_denied(|input| input.members[1].address = "10.0.0.1:7400".into(), "distinct");
    assert_denied(|input| input.members[0].secret_key = "AB".repeat(32), "lowercase hex");
    assert_denied(|input| input.members[0].secret_key = "ab".repeat(31), "lowercase hex");
    assert_denied(|input| input.members[0].secret_key = "00".repeat(32), "all zero");
    assert_denied(|input| input.members[1].secret_key = "11".repeat(32), "keys must be distinct");
    assert_denied(|input| input.client = "node-d".into(), "client");
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn cohort_input_denies_workload_timing_and_profile_violations() {
    assert_denied(|input| input.requests.clear(), "request count");
    assert_denied(|input| input.requests = (0..5).map(|index| format!("r-{index}")).collect(), "request count");
    assert_denied(|input| input.requests[1] = input.requests[0].clone(), "distinct");
    assert_denied(|input| input.requests[0] = "Request One".into(), "lowercase ASCII");
    assert_denied(|input| input.tick_millis = MIN_GUEST_TICK_MILLIS - 1, "tick");
    assert_denied(|input| input.run_millis = input.tick_millis * MIN_GUEST_RUN_TICKS - 1, "run duration");
    assert_denied(|input| input.run_millis = MAX_GUEST_RUN_MILLIS + 1, "run duration");
    assert_denied(|input| input.protocol.participants[2].guest_id = 9, "member guest ids");
    assert_denied(|input| input.protocol.participants[2].guest_id = 1, "member guest ids");
    assert_denied(|input| input.protocol.participants.truncate(2), "member guest ids");
    assert_denied(|input| input.protocol.participants[0].generation = 2, "service generation");
    assert_denied(|input| input.protocol.non_claims.clear(), "protocol profile");
    assert_denied(|input| input.workload.observation_mode = chaoscontrol_smr::ObservationMode::Sampled, "lossless");
    assert_denied(|input| input.workload.initial_state_ref = labelled("other", "state"), "empty application state");
    assert_denied(|input| input.workload.bounds.maximum_commands = 1, "command bound");
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn cohort_input_denies_unknown_fields_and_oversize_bytes() {
    let mut value = serde_json::to_value(fixture_input(guest_addresses())).expect("input value");
    value["shared_run_directory"] = serde_json::json!("/run/molten");
    let unknown = serde_json::to_vec(&value).expect("unknown-field JSON");
    assert!(decode_guest_input(&unknown).expect_err("unknown field").to_string().contains("malformed JSON"));
    let oversize = vec![b' '; MAX_GUEST_INPUT_BYTES + 1];
    assert!(decode_guest_input(&oversize).expect_err("oversize").to_string().contains("byte bound"));
}
