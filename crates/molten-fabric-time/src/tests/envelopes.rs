//! Unit tests for `molten-fabric-time` `kamacite-preserves-packed-canonical-v2` `vein_envelope`
//! encode/decode parity and fail-closed tamper/drift rejection.
// r[verify molten.preserves.kamacite_envelope_canonical_v2]
// r[verify molten.preserves.mantle_coord_and_rising_tide_envelopes]

use super::*;

fn verify_profile_event_and_run_envelopes(valid_ref: &str) {
    let profile = simulation_profile();
    let profile_env = canonical::encode_profile_envelope(&profile).expect("encode profile envelope");
    let decoded_profile = canonical::decode_profile_envelope(&profile_env.canonical_bytes).expect("decode profile");
    assert_eq!(decoded_profile, profile_env);
    assert_eq!(
        decoded_profile.to_json_projection().expect("json").format,
        molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2
    );

    let event = canonical::named_event(canonical::EventHeader {
        profile_ref: &profile.profile_ref,
        kind: canonical::EventKind::Timer,
        generation: 1,
        subject: "timer-svc",
        action: "deliver",
        ticks: 42,
    })
    .expect("named event");
    let event_env = canonical::encode_event_envelope(&event).expect("encode event envelope");
    let decoded_event = canonical::decode_event_envelope(&event_env.canonical_bytes).expect("decode event");
    assert_eq!(decoded_event.envelope_digest, event_env.envelope_digest);
    assert_eq!(decoded_event.canonical_bytes, event_env.canonical_bytes);

    let run = canonical::run(canonical::RunReport {
        profile_ref: profile.profile_ref.clone(),
        profile_kind: "deterministic-simulation".to_owned(),
        generation: 1,
        initial_state_ref: valid_ref.to_owned(),
        scheduler_trace_ref: valid_ref.to_owned(),
        entropy_trace_ref: valid_ref.to_owned(),
        fault_plan_ref: valid_ref.to_owned(),
        terminal_outcome_ref: valid_ref.to_owned(),
        final_time_ticks: 100,
        timer_events: 1,
        scheduler_events: 2,
        entropy_events: 0,
        deadline_lease_events: 0,
        fault_events: 0,
        live_clock_observed: false,
        shared_conformance_passed: true,
        evidence_refs: vec![event.evidence_ref.clone()],
        non_claims: REQUIRED_TIME_NON_CLAIMS.to_vec(),
    })
    .expect("run report");
    let run_env = canonical::encode_run_envelope(&run).expect("encode run envelope");
    let (readback, decoded_run_env) = canonical::decode_run_envelope(&run_env.canonical_bytes).expect("decode run");
    assert_eq!(readback.report_ref, run.report_ref);
    assert_eq!(readback.final_time_ticks, 100);
    assert_eq!(decoded_run_env.envelope_digest, run_env.envelope_digest);
}

#[test]
fn fabric_time_profile_event_run_and_schedule_round_trip_in_canonical_v2_envelopes() {
    let valid_ref = molten_preserves_shell::content_ref_from_bytes(b"trace-placeholder");
    verify_profile_event_and_run_envelopes(&valid_ref);

    let schedule = crate::DurableScheduleV1::new_interval(crate::IntervalSpec {
        schedule_id: "mantle-gc-hourly".to_owned(),
        target_job: "mantle.gc.sweep".to_owned(),
        every_ticks: 3_600,
        first_due_tick: 10_000,
        lease_ttl_ticks: 300,
        catch_up: crate::CatchUpPolicy::RunLatestOnce,
    })
    .expect("durable schedule");
    let sched_env = canonical::encode_durable_schedule_envelope(&schedule).expect("encode schedule");
    let (decoded_sched, decoded_sched_env) =
        canonical::decode_durable_schedule_envelope(&sched_env.canonical_bytes).expect("decode schedule");
    assert_eq!(decoded_sched, schedule);
    assert_eq!(decoded_sched_env.envelope_digest, sched_env.envelope_digest);

    let slot_receipt = crate::CompletedSlotReceipt {
        schedule_id: "mantle-gc-hourly".to_owned(),
        slot_epoch: 10_000,
        fence_term: 3,
        fence_index: 9,
        completed_by_node: "aspen-1".to_owned(),
        completed_at_tick: 10_005,
        receipt_ref: Some(valid_ref),
    };
    let receipt_env = canonical::encode_completed_slot_receipt_envelope(&slot_receipt).expect("encode slot receipt");
    let (decoded_receipt, decoded_receipt_env) =
        canonical::decode_completed_slot_receipt_envelope(&receipt_env.canonical_bytes).expect("decode slot receipt");
    assert_eq!(decoded_receipt, slot_receipt);
    assert_eq!(decoded_receipt_env.envelope_digest, receipt_env.envelope_digest);
}

#[test]
fn fabric_time_envelopes_fail_closed_on_tampered_bytes_trailing_bytes_and_schema_mismatch() {
    let schedule = crate::DurableScheduleV1::new_interval(crate::IntervalSpec {
        schedule_id: "rising-tide-nightly".to_owned(),
        target_job: "rising-tide.verify".to_owned(),
        every_ticks: 86_400,
        first_due_tick: 1_000,
        lease_ttl_ticks: 600,
        catch_up: crate::CatchUpPolicy::SkipMissed,
    })
    .expect("durable schedule");
    let env = canonical::encode_durable_schedule_envelope(&schedule).expect("encode schedule");

    // Trailing byte denies fail-closed.
    let mut with_trailing = env.canonical_bytes.clone();
    with_trailing.push(0x00);
    assert!(canonical::decode_durable_schedule_envelope(&with_trailing).is_err());

    // Single-byte payload mutation denies fail-closed.
    let mut mutated = env.canonical_bytes.clone();
    if let Some(pos) = mutated.windows(7).position(|window| window == b"nightly") {
        mutated[pos] = b'm';
    }
    assert!(canonical::decode_durable_schedule_envelope(&mutated).is_err());

    // Decoding a schedule envelope as an event or run envelope denies fail-closed (schema mismatch).
    assert!(canonical::decode_event_envelope(&env.canonical_bytes).is_err());
    assert!(canonical::decode_run_envelope(&env.canonical_bytes).is_err());
    assert!(canonical::decode_profile_envelope(&env.canonical_bytes).is_err());
}
