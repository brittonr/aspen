//! Guest record framing and observation checks over a real wire projection.

use super::*;
use crate::fabric_consistency::chaoscontrol::ChaosControlChainProjector;
use crate::fabric_consistency::chaoscontrol::ChaosControlConformanceProfile;
use crate::fabric_consistency::chaoscontrol::ChaosControlObservationMode;
use crate::fabric_consistency::chaoscontrol::CommittedApplyObservation;
use crate::fabric_consistency::chaoscontrol::conformance::wire;

const FIRST_SEQUENCE: u64 = 5;

fn observation_record(input: &GuestInput, group_ref: &str) -> GuestRecord {
    let plan = chaoscontrol_smr::admit_profile(&input.workload).expect("plan");
    let participant = input.participant_for_guest(1).expect("participant");
    let mut projector = ChaosControlChainProjector::bind(
        ChaosControlConformanceProfile {
            chaoscontrol_profile_ref: plan.profile_ref.clone(),
            observation_mode: ChaosControlObservationMode::Lossless,
            max_command_bytes: plan.profile.bounds.maximum_command_bytes,
            max_projected_observations: plan.profile.bounds.maximum_commands,
        },
        &plan.profile.initial_state_ref,
    )
    .expect("projector");
    let (request_ref, command_ref) = request_refs("guest-request-1").expect("request refs");
    let observation = projector
        .project(&CommittedApplyObservation {
            group_ref: group_ref.to_string(),
            replica_ref: participant.participant_ref.clone(),
            command_index: 1,
            operation_ref: request_ref,
            command_bytes: b"fixture-command".to_vec(),
            command_ref,
            application_state_ref: labelled("state", "after-one"),
            lifecycle_generation: participant.generation,
            application_receipt_ref: labelled("receipt", "one"),
        })
        .expect("projection");
    let context = wire::ProjectionContext {
        group_ref: group_ref.to_string(),
        source_sequence: FIRST_SEQUENCE,
        boundary_ref: labelled("boundary", "one"),
        scheduler_ref: labelled("scheduler", "unbound"),
        transition_class_ref: labelled("transition", "apply"),
    };
    let bound = wire::project(&input.protocol, &plan, &context, &observation).expect("wire projection");
    let mut envelope = bound.envelope;
    envelope.scheduler_ref = String::new();
    GuestRecord::Observation {
        envelope,
        apply: bound.apply,
    }
}

fn terminal() -> GuestRecord {
    GuestRecord::Terminal {
        status: "complete".into(),
        exported: 2,
        dropped: 0,
        denied: 1,
        term: 3,
        commit_index: 4,
        last_applied: 4,
        role: "leader".into(),
        listener_cleanup: "clean".into(),
        abandoned_sessions: 1,
    }
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn records_frame_as_bounded_prefixed_lines() {
    let input = fixture_input(guest_addresses());
    let group_ref = labelled("group", "fixture");
    for record in [terminal(), observation_record(&input, &group_ref)] {
        let line = encode_record(&record).expect("encoded record");
        assert!(line.starts_with(GUEST_RECORD_PREFIX));
        assert!(!line.contains('\n'));
        assert_eq!(decode_record(&line).expect("decoded record"), Some(record));
    }
    assert_eq!(decode_record("test chaoscontrol_guest_node ... ok").expect("libtest line"), None);
    let unknown = format!("{GUEST_RECORD_PREFIX}{{\"record\":\"signal\",\"file\":\"start\"}}");
    assert!(decode_record(&unknown).is_err());
    let oversize = format!("{GUEST_RECORD_PREFIX}{}", " ".repeat(MAX_GUEST_RECORD_BYTES));
    assert!(decode_record(&oversize).expect_err("oversize").to_string().contains("line bound"));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn observation_records_carry_inline_projection_within_one_hypercall_page() {
    let input = fixture_input(guest_addresses());
    let group_ref = labelled("group", "fixture");
    let record = observation_record(&input, &group_ref);
    let GuestRecord::Observation { envelope, apply } = &record else {
        panic!("observation record");
    };
    let inline = envelope.projection.as_ref().expect("inline projection bytes");
    assert_eq!(envelope.projection_ref, chaoscontrol_smr::observation::projection_ref(inline));
    assert_eq!(envelope.source_sequence, FIRST_SEQUENCE);
    assert_eq!(apply.chain.event_sequence, FIRST_SEQUENCE);
    assert!(serde_json::to_vec(envelope).expect("envelope JSON").len() <= MAX_GUEST_ENVELOPE_BYTES);
    validate_guest_observation(&input, &group_ref, &labelled("scheduler", "vmm"), &record).expect("valid record");
    let mut oversize = record.clone();
    if let GuestRecord::Observation { envelope, .. } = &mut oversize {
        envelope.projection = Some(vec![b'0'; MAX_GUEST_ENVELOPE_BYTES]);
    }
    assert!(encode_record(&oversize).expect_err("oversize envelope").to_string().contains("hypercall page"));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn observation_validation_denies_bound_scheduler_tamper_and_sequence_drift() {
    let input = fixture_input(guest_addresses());
    let group_ref = labelled("group", "fixture");
    let scheduler_ref = labelled("scheduler", "vmm");
    let record = observation_record(&input, &group_ref);
    let mutated = |mutate: fn(&mut chaoscontrol_smr::observation::ProtocolObservation)| {
        let mut changed = record.clone();
        if let GuestRecord::Observation { envelope, .. } = &mut changed {
            mutate(envelope);
        }
        validate_guest_observation(&input, &group_ref, &scheduler_ref, &changed)
            .expect_err("mutated")
            .to_string()
    };
    assert!(mutated(|envelope| envelope.scheduler_ref = "blake3:00".into()).contains("scheduler_ref"));
    assert!(mutated(|envelope| envelope.source_sequence += 1).contains("chain event"));
    assert!(mutated(|envelope| envelope.projection = None).contains("wire validation"));
    assert!(
        mutated(|envelope| {
            if let Some(bytes) = envelope.projection.as_mut() {
                bytes[0] ^= 1;
            }
        })
        .contains("wire validation")
    );
    let other_group = labelled("group", "other");
    let denied = validate_guest_observation(&input, &other_group, &scheduler_ref, &record).expect_err("group");
    assert!(denied.to_string().contains("wire validation"));
    assert!(validate_guest_observation(&input, &group_ref, &scheduler_ref, &terminal()).is_err());
}
