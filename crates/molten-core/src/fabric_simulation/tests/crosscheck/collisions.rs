use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The pre-repair `workload_ref` material: raw NUL-delimited fields without length framing.
fn legacy_unframed_workload_material(steps: &[LiveWorkloadStep]) -> Vec<u8> {
    let mut material = b"molten.fabric-simulation.live-workload.v1".to_vec();
    for step in steps {
        material.push(0);
        material.extend_from_slice(&step.sequence.to_le_bytes());
        material.push(0);
        material.extend_from_slice(step.class.as_str().as_bytes());
        material.push(0);
        material.extend_from_slice(step.request_ref.as_bytes());
        material.push(0);
        for class in &step.permitted {
            material.extend_from_slice(class.as_str().as_bytes());
            material.extend_from_slice(b",");
        }
        material.push(0);
        if let Some(key) = &step.ordering_key {
            material.extend_from_slice(key.as_bytes());
        }
    }
    debug_assert!(!material.is_empty());
    debug_assert!(material.starts_with(b"molten.fabric-simulation.live-workload.v1"));
    material
}

fn colliding_live_workloads() -> (Vec<LiveWorkloadStep>, Vec<LiveWorkloadStep>) {
    let two_steps = vec![
        live_step(1, 'a', vec![OutcomeClass::Delivered], Some("node-a")),
        live_step(2, 'b', vec![OutcomeClass::Delivered], Some("node-a")),
    ];
    let second = &two_steps[1];
    let mut forged_key = String::from("node-a");
    forged_key.push('\0');
    forged_key.push_str(core::str::from_utf8(&second.sequence.to_le_bytes()).expect("small sequence is utf-8"));
    forged_key.push('\0');
    forged_key.push_str(second.class.as_str());
    forged_key.push('\0');
    forged_key.push_str(&second.request_ref);
    forged_key.push_str("\0delivered,\0node-a");
    let one_step = vec![live_step(1, 'a', vec![OutcomeClass::Delivered], Some(&forged_key))];
    (one_step, two_steps)
}

#[test]
fn live_workload_ref_frames_fields_so_a_forged_ordering_key_cannot_collide() {
    // r[verify molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    let (one_step, two_steps) = colliding_live_workloads();
    assert_eq!(
        legacy_unframed_workload_material(&one_step),
        legacy_unframed_workload_material(&two_steps),
        "fixture must reproduce the pre-repair collision"
    );

    assert_ne!(parity::workload_ref(&one_step), parity::workload_ref(&two_steps));
    assert_eq!(parity::workload_ref(&two_steps), parity::workload_ref(&two_steps));
    assert!(matches!(
        LiveWorkload::new(one_step),
        Err(issues) if issues == vec![LiveDifferentialIssue::MalformedOrderingKey(0)]
    ));
    assert!(LiveWorkload::new(two_steps).is_ok());
}

#[test]
fn live_workload_rejects_nul_and_control_bytes_in_ordering_keys() {
    // r[verify molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    for key in ["node\0a", "\0", "node\na", "node\u{7f}", "node\u{85}"] {
        assert!(
            matches!(
                LiveWorkload::new(vec![live_step(1, 'a', vec![OutcomeClass::Delivered], Some(key))]),
                Err(issues) if issues == vec![LiveDifferentialIssue::MalformedOrderingKey(0)]
            ),
            "control-bearing key {key:?} must be rejected"
        );
    }
    let longest = "k".repeat(256);
    for key in ["node-a", "node a/ü", longest.as_str()] {
        assert!(LiveWorkload::new(vec![live_step(1, 'a', vec![OutcomeClass::Delivered], Some(key))]).is_ok());
    }
    assert!(LiveWorkload::new(vec![live_step(1, 'a', vec![OutcomeClass::Delivered], Some(&"k".repeat(257)))]).is_err());
}

#[test]
fn live_workload_ref_distinguishes_absent_and_present_ordering_keys_and_permitted_lists() {
    // r[verify molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    let without_key = live_workload(vec![live_step(1, 'a', vec![OutcomeClass::Delivered], None)]);
    let with_key = live_workload(vec![live_step(1, 'a', vec![OutcomeClass::Delivered], Some("none"))]);
    let split_permitted = live_workload(vec![live_step(
        1,
        'a',
        vec![OutcomeClass::Delivered, OutcomeClass::Delayed],
        None,
    )]);
    assert_ne!(without_key.workload_ref, with_key.workload_ref);
    assert_ne!(without_key.workload_ref, split_permitted.workload_ref);
}

#[test]
fn live_differential_rejects_unsupported_or_unpermitted_simulated_classes() {
    // r[verify molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    let workload = live_workload(vec![
        live_step(1, 'a', vec![OutcomeClass::Delivered, OutcomeClass::Delayed], None),
        live_step(2, 'b', vec![OutcomeClass::Delivered], None),
    ]);
    let live = [Some(OutcomeClass::Delayed), Some(OutcomeClass::Delivered)];

    let unsupported = [Some(OutcomeClass::Unsupported), Some(OutcomeClass::Delivered)];
    let decision = evaluate_live_differential(&workload, &unsupported, &live);
    assert_eq!(decision, LiveDifferentialDecision::Incomplete {
        incomplete: vec![IncompleteStep {
            step: 0,
            side: DifferentialSide::Simulated,
            reason: IncompleteReason::Unsupported,
        }],
        divergences: Vec::new(),
    });

    let unpermitted = [Some(OutcomeClass::Backpressured), Some(OutcomeClass::Delivered)];
    assert_eq!(evaluate_live_differential(&workload, &unpermitted, &live), LiveDifferentialDecision::Failure {
        outcome: UnpermittedOutcome {
            step: 0,
            simulated: OutcomeClass::Backpressured,
            live: OutcomeClass::Delayed,
        },
    });

    let permitted = [Some(OutcomeClass::Delivered), Some(OutcomeClass::Delivered)];
    assert_eq!(evaluate_live_differential(&workload, &permitted, &live).result_kind(), "permitted-divergence");
}

#[test]
fn simulation_refs_reject_uppercase_digest_hex() {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    assert!(valid_ref(&content_ref('a')));
    assert!(!valid_ref(&content_ref('A')));
    assert!(!valid_ref(&format!("blake3:{}F", "a".repeat(TEST_DIGEST_HEX_LENGTH - 1))));
    let mut uppercase_request = live_step(1, 'a', vec![OutcomeClass::Delivered], None);
    uppercase_request.request_ref = content_ref('A');
    assert!(matches!(
        LiveWorkload::new(vec![uppercase_request]),
        Err(issues) if issues == vec![LiveDifferentialIssue::MalformedRequestRef(0)]
    ));
}
