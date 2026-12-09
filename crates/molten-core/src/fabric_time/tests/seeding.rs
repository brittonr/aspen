use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn deterministic_entropy_is_reproducible_and_secret_free_in_metadata() {
    let profile = profile();
    let first =
        draw_deterministic_entropy(&profile, ACTIVE_GENERATION, &open_simulation_stream(), EntropyRequest::Bytes {
            count: ENTROPY_BYTES,
        })
        .expect("first draw");
    let second =
        draw_deterministic_entropy(&profile, ACTIVE_GENERATION, &open_simulation_stream(), EntropyRequest::Bytes {
            count: ENTROPY_BYTES,
        })
        .expect("second draw");
    assert_eq!(first.value, second.value);
    let metadata = entropy_evidence_metadata(&open_simulation_stream(), &first);
    assert_eq!(metadata.request_bytes, ENTROPY_BYTES);
    assert_eq!(metadata.end_position_bytes, ENTROPY_BYTES);
}

#[test]
fn deterministic_entropy_stream_is_chunk_invariant_and_exhaustion_fails() {
    let profile = profile();
    let whole =
        draw_deterministic_entropy(&profile, ACTIVE_GENERATION, &open_simulation_stream(), EntropyRequest::Bytes {
            count: ENTROPY_BYTES,
        })
        .expect("whole draw");
    let half_count = ENTROPY_BYTES / HALF_DIVISOR;
    let first =
        draw_deterministic_entropy(&profile, ACTIVE_GENERATION, &open_simulation_stream(), EntropyRequest::Bytes {
            count: half_count,
        })
        .expect("first half");
    let second = draw_deterministic_entropy(&profile, ACTIVE_GENERATION, &first.next, EntropyRequest::Bytes {
        count: half_count,
    })
    .expect("second half");
    let mut joined = match first.value {
        EntropyValue::Bytes(bytes) => bytes,
        EntropyValue::Choice(_) => panic!("expected bytes"),
    };
    match second.value {
        EntropyValue::Bytes(bytes) => joined.extend(bytes),
        EntropyValue::Choice(_) => panic!("expected bytes"),
    }
    assert_eq!(whole.value, EntropyValue::Bytes(joined));

    let mut bounded_descriptor = descriptor(TimeProfileKind::DeterministicSimulation);
    bounded_descriptor.max_entropy_request_bytes = ENTROPY_BYTES;
    bounded_descriptor.max_entropy_total_bytes = ENTROPY_BYTES;
    let bounded = admit_time_profile(&bounded_descriptor).expect("bounded profile");
    let stream = open_entropy_stream(&bounded, ACTIVE_GENERATION, &EntropyStreamRequest {
        profile_ref: bounded.profile_ref.clone(),
        stream_id: "bounded-stream".to_string(),
        purpose: "bounded-purpose".to_string(),
        capability_ref: reference('b'),
        generation: ACTIVE_GENERATION,
        mode: EntropyMode::DeterministicSimulation,
        explicit_simulation_seed: Some(SIMULATION_SEED),
        explicit_simulation_seed_ref: Some(reference('c')),
    })
    .expect("bounded stream");
    let exhausted = draw_deterministic_entropy(&bounded, ACTIVE_GENERATION, &stream, EntropyRequest::Bytes {
        count: ENTROPY_BYTES,
    })
    .expect("fill entropy budget");
    assert!(matches!(
        draw_deterministic_entropy(&bounded, ACTIVE_GENERATION, &exhausted.next, EntropyRequest::Bytes { count: 1 },),
        Err(EntropyError::TotalLimitExceeded { .. })
    ));
}

#[test]
fn entropy_choices_are_bounded_and_production_bytes_are_exact() {
    let profile = profile();
    let choice = draw_deterministic_entropy(
        &profile,
        ACTIVE_GENERATION,
        &open_simulation_stream(),
        EntropyRequest::BoundedChoice {
            upper_exclusive: CHOICE_UPPER,
        },
    )
    .expect("choice");
    assert!(matches!(choice.value, EntropyValue::Choice(value) if value < CHOICE_UPPER));

    let live_profile = admit_time_profile(&descriptor(TimeProfileKind::Live)).expect("live profile");
    let production = open_entropy_stream(&live_profile, ACTIVE_GENERATION, &EntropyStreamRequest {
        profile_ref: live_profile.profile_ref.clone(),
        stream_id: "production".to_string(),
        purpose: "token".to_string(),
        capability_ref: reference('b'),
        generation: ACTIVE_GENERATION,
        mode: EntropyMode::ProductionCryptographic,
        explicit_simulation_seed: None,
        explicit_simulation_seed_ref: None,
    })
    .expect("production stream");
    assert!(matches!(
        consume_production_entropy(
            &live_profile,
            ACTIVE_GENERATION,
            &production,
            EntropyRequest::Bytes { count: ENTROPY_BYTES },
            vec![0; usize::try_from(ENTROPY_BYTES - 1).expect("short byte count fits usize")],
        ),
        Err(EntropyError::SuppliedByteCountMismatch { .. })
    ));
}

#[test]
fn entropy_rejects_stale_generation_empty_requests_and_wrong_mode() {
    let profile = profile();
    let stream = open_simulation_stream();
    assert_eq!(
        open_entropy_stream(&profile, ACTIVE_GENERATION, &EntropyStreamRequest {
            profile_ref: profile.profile_ref.clone(),
            stream_id: "missing-seed-ref".to_string(),
            purpose: "missing-seed-ref".to_string(),
            capability_ref: reference('b'),
            generation: ACTIVE_GENERATION,
            mode: EntropyMode::DeterministicSimulation,
            explicit_simulation_seed: Some(SIMULATION_SEED),
            explicit_simulation_seed_ref: None,
        },),
        Err(EntropyError::MissingSimulationSeedRef)
    );
    assert!(matches!(
        open_entropy_stream(&profile, ACTIVE_GENERATION, &EntropyStreamRequest {
            profile_ref: profile.profile_ref.clone(),
            stream_id: "wrong-mode".to_string(),
            purpose: "wrong-mode".to_string(),
            capability_ref: reference('b'),
            generation: ACTIVE_GENERATION,
            mode: EntropyMode::ProductionCryptographic,
            explicit_simulation_seed: None,
            explicit_simulation_seed_ref: None,
        },),
        Err(EntropyError::WrongMode { .. })
    ));
    assert!(matches!(
        draw_deterministic_entropy(&profile, STALE_GENERATION, &stream, EntropyRequest::Bytes { count: 1 },),
        Err(EntropyError::StaleGeneration { .. })
    ));
    assert_eq!(
        draw_deterministic_entropy(&profile, ACTIVE_GENERATION, &stream, EntropyRequest::Bytes { count: 0 },),
        Err(EntropyError::EmptyRequest)
    );
    assert!(matches!(
        consume_production_entropy(&profile, ACTIVE_GENERATION, &stream, EntropyRequest::Bytes { count: 1 }, vec![0],),
        Err(EntropyError::WrongMode { .. })
    ));
}

// r[verify molten.fabric_time.entropy_capability_evidence]
#[test]
fn entropy_evidence_binds_the_admitted_stream_capability() {
    let profile = profile();
    let stream = open_simulation_stream();
    let transition = draw_deterministic_entropy(&profile, ACTIVE_GENERATION, &stream, EntropyRequest::Bytes {
        count: ENTROPY_BYTES,
    })
    .expect("draw");
    let metadata = entropy_evidence_metadata(&stream, &transition);
    assert_eq!(metadata.capability_ref, reference('b'));
    assert_eq!(verify_entropy_evidence_capability(&stream, &metadata.capability_ref), Ok(()));
}

// r[verify molten.fabric_time.entropy_capability_evidence]
#[test]
fn entropy_replay_rejects_a_mismatched_capability_with_a_typed_diagnostic() {
    let stream = open_simulation_stream();
    assert_eq!(
        verify_entropy_evidence_capability(&stream, &reference('d')),
        Err(EntropyError::CapabilityMismatch {
            expected: reference('b'),
            actual: reference('d'),
        })
    );
    assert_eq!(
        verify_entropy_evidence_capability(&stream, "capability-label"),
        Err(EntropyError::MalformedCapabilityRef("capability-label".to_string()))
    );
}
