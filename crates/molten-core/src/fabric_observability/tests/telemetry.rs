//! Positive and negative tests for `CardinalityBudget`, `RedactionPolicy`, and capsule separation.

use alloc::collections::*;

use super::*;

fn small_budget_config() -> CardinalityBudgetConfig {
    CardinalityBudgetConfig {
        max_series: 3,
        max_labels_per_series: 3,
        max_label_name_bytes: 32,
        max_label_value_bytes: 64,
        max_values_per_label_key: 2,
    }
}

// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
#[test]
fn cardinality_budget_caps_label_bursts_and_series_growth_into_bounded_overflow() {
    let mut budget = CardinalityBudget::new(small_budget_config()).expect("valid budget");

    let first = budget.admit("aspen_actor_turns_total", &[("actor", "alpha"), ("node", "n1")]).expect("admit first");
    assert!(matches!(first, CardinalityDecision::Admitted { active_series: 1, .. }));

    let repeat = budget
        .admit("aspen_actor_turns_total", &[("node", "n1"), ("actor", "alpha")])
        .expect("idempotent repeat");
    assert_eq!(repeat, first);
    assert_eq!(budget.active_series_count(), 1);
    assert_eq!(budget.overflow_count(), 0);

    let second = budget.admit("aspen_actor_turns_total", &[("actor", "beta"), ("node", "n1")]).expect("admit second");
    assert!(matches!(second, CardinalityDecision::Admitted { active_series: 2, .. }));

    let label_burst = budget
        .admit("aspen_actor_turns_total", &[("actor", "gamma"), ("node", "n1")])
        .expect("fold label burst");
    assert!(matches!(
        label_burst,
        CardinalityDecision::FoldedToOverflow {
            overflow_count: 1,
            reason: CardinalityOverflowReason::LabelValueLimitReached { ref label_name },
            ..
        } if label_name == "actor"
    ));
    assert_eq!(budget.active_series_count(), 2);
    assert_eq!(budget.distinct_values_for_label("actor"), 2);

    let third = budget.admit("aspen_actor_turns_total", &[("actor", "alpha"), ("node", "n2")]).expect("admit third");
    assert!(matches!(third, CardinalityDecision::Admitted { active_series: 3, .. }));

    for index in 0..20_u32 {
        let metric = format!("rogue_metric_{index}");
        let decision = budget.admit(&metric, &[("node", "n1")]).expect("fold series burst");
        assert!(matches!(
            decision,
            CardinalityDecision::FoldedToOverflow {
                ref overflow_series_key,
                reason: CardinalityOverflowReason::SeriesLimitReached,
                ..
            } if overflow_series_key.metric_name == OVERFLOW_SERIES_METRIC
                && overflow_series_key
                    .labels
                    .iter()
                    .any(|(k, v)| k == "source_metric" && v == OVERFLOW_LABEL_VALUE)
        ));
    }
    assert_eq!(budget.active_series_count(), 3);
    assert_eq!(budget.overflow_count(), 21);
}

// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
#[test]
fn cardinality_budget_rejects_zero_bounds_and_malformed_labels_fail_closed() {
    let mut bad_config = small_budget_config();
    bad_config.max_series = 0;
    assert_eq!(CardinalityBudget::new(bad_config), Err(CardinalityIssue::ZeroBound("max_series")));

    let mut budget = CardinalityBudget::new(small_budget_config()).expect("budget");
    assert_eq!(budget.admit("bad metric!", &[]), Err(CardinalityIssue::InvalidMetricName));
    assert_eq!(
        budget.admit("valid_metric", &[("k", "a"), ("k", "b")]),
        Err(CardinalityIssue::DuplicateLabelName("k".to_string()))
    );
    assert_eq!(
        budget.admit("valid_metric", &[("a", "1"), ("b", "2"), ("c", "3"), ("d", "4")]),
        Err(CardinalityIssue::LabelCountExceeded { maximum: 3 })
    );
}

// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
#[test]
fn redaction_policy_scrubs_keys_ucan_tokens_credentials_and_verifies_zero_leakage() {
    let mut policy = RedactionPolicy::strict_default();
    policy.add_sensitive_pattern("vault-master-seed").expect("add custom pattern");

    let live_ed25519_key: [u8; 8] = [0xde, 0xad, 0xbe, 0xef, 0x01, 0x23, 0x45, 0x67];
    let live_ucan = b"eyJhbGciOiJFZERTQSJ9.payload.sig";

    let raw_attributes = vec![
        ("service".to_string(), "aspen-node".to_string()),
        ("authorization".to_string(), "Bearer live-secret-token".to_string()),
        ("ucan_token".to_string(), "eyJhbGciOiJFZERTQSJ9.payload.sig".to_string()),
        ("note".to_string(), "iroh-ticket:raw-endpoint-ticket".to_string()),
        ("private_key_blob".to_string(), "-----BEGIN PRIVATE KEY-----\nabc".to_string()),
        ("config_path".to_string(), "/var/lib/aspen/keys/node.key".to_string()),
        ("detail".to_string(), "loaded vault-master-seed".to_string()),
    ];
    let scrubbed = policy.redact_attributes(&raw_attributes);
    assert_eq!(scrubbed.redacted_count, 6);
    assert_eq!(scrubbed.attributes[0], ("service".to_string(), "aspen-node".to_string()));
    for (_, value) in &scrubbed.attributes[1..] {
        assert_eq!(value, DEFAULT_REDACTION_MARKER);
    }

    let rendered: Vec<(&str, &str)> = scrubbed.attributes.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    policy
        .verify_zero_leakage(&rendered, &[&live_ed25519_key, live_ucan])
        .expect("scrubbed attributes leak zero secrets");

    let binary_scrubbed = policy.redact_bytes("ed25519_secret", &live_ed25519_key);
    assert!(binary_scrubbed.is_redacted);
    assert_eq!(binary_scrubbed.bytes, DEFAULT_REDACTION_MARKER.as_bytes());

    let hex_leak = [("debug_tag", "key=deadbeef01234567")];
    assert_eq!(
        policy.verify_zero_leakage(&hex_leak, &[&live_ed25519_key]),
        Err(RedactionIssue::LeakageDetected {
            field_name: "debug_tag".to_string(),
            category: SensitiveCategory::ForbiddenRawSecret,
        })
    );
    assert_eq!(RedactionPolicy::with_marker("secret:bad"), Err(RedactionIssue::MarkerLooksSensitive));
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
#[test]
fn capsule_seal_enforces_scope_separation_and_grant_revocation_fencing() {
    authorize_capsule_seal(CapsuleSealAuthorization {
        requested_kind: CapsuleKind::DiagnosticRedacted,
        held_scope: CapsuleCaptureScope::DiagnosticOnly,
        capture_grant_generation: 3,
        current_grant_generation: 3,
        is_grant_revoked: false,
    })
    .expect("diagnostic scope authorizes DiagnosticRedacted");

    assert_eq!(
        authorize_capsule_seal(CapsuleSealAuthorization {
            requested_kind: CapsuleKind::ReplayComplete,
            held_scope: CapsuleCaptureScope::DiagnosticOnly,
            capture_grant_generation: 3,
            current_grant_generation: 3,
            is_grant_revoked: false,
        }),
        Err(CapsuleIssue::UnauthorizedCaptureScope {
            requested: CapsuleKind::ReplayComplete,
            held: CapsuleCaptureScope::DiagnosticOnly,
        })
    );

    assert_eq!(
        authorize_capsule_seal(CapsuleSealAuthorization {
            requested_kind: CapsuleKind::ReplayComplete,
            held_scope: CapsuleCaptureScope::ReplayComplete,
            capture_grant_generation: 3,
            current_grant_generation: 4,
            is_grant_revoked: false,
        }),
        Err(CapsuleIssue::GrantRevokedAtSeal {
            expected_generation: 3,
            current_generation: 4,
        })
    );
    assert_eq!(
        authorize_capsule_seal(CapsuleSealAuthorization {
            requested_kind: CapsuleKind::DiagnosticRedacted,
            held_scope: CapsuleCaptureScope::ReplayComplete,
            capture_grant_generation: 3,
            current_grant_generation: 3,
            is_grant_revoked: true,
        }),
        Err(CapsuleIssue::GrantRevokedAtSeal {
            expected_generation: 3,
            current_generation: 3,
        })
    );
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
#[test]
fn diagnostic_capsule_validation_rejects_unredacted_secrets_and_sealing_scrubs_them() {
    let policy = RedactionPolicy::strict_default();
    let raw_capsule = FlightCapsule {
        schema: FLIGHT_CAPSULE_SCHEMA.to_string(),
        capsule_id: "cap-diag-01".to_string(),
        kind: CapsuleKind::DiagnosticRedacted,
        capture_grant_generation: 1,
        eviction_watermark: EvictionWatermark {
            evicted_turn_count: 5,
            earliest_retained_turn_index: 5,
        },
        closure: CapsuleClosure {
            starting_state_root: test_ref("root-5"),
            starting_state_entries: BTreeMap::new(),
            artifact_refs: vec![test_ref("art-1")],
            schema_refs: vec![test_ref("schema-1")],
            policy_refs: vec![test_ref("policy-1")],
            is_closure_complete: false,
        },
        turns: vec![CapsuleTurnRecord {
            turn_index: 5,
            turn_ref: test_ref("turn-5"),
            actor: "actor:auth".to_string(),
            actor_incarnation_id: Some("inc-auth".to_string()),
            actor_generation: Some(2),
            cause_kind: "external".to_string(),
            causal_parent_ref: Some(test_ref("parent-5")),
            before_state_root: test_ref("root-5"),
            after_state_root: test_ref("root-6"),
            state_entries_after: BTreeMap::new(),
            effects: vec![CapsuleEffectRecord {
                sequence: 1,
                effect_kind: "authorization".to_string(),
                input_bytes: b"Bearer super-secret-token".to_vec(),
                output_bytes: b"ok".to_vec(),
                is_redacted: false,
                is_non_exportable: true,
            }],
        }],
    };
    let unredacted_err = validate_capsule_for_kind(&raw_capsule, &policy).expect_err("unredacted secret rejected");
    assert!(unredacted_err.contains(&CapsuleIssue::UnredactedSecretInDiagnosticCapsule {
        turn_index: 5,
        sequence: 1,
    }));

    let sealed = seal_diagnostic_capsule(&raw_capsule, &policy);
    assert_eq!(sealed.kind, CapsuleKind::DiagnosticRedacted);
    assert!(sealed.turns[0].effects[0].is_redacted);
    assert_eq!(sealed.turns[0].effects[0].input_bytes, DEFAULT_REDACTION_MARKER.as_bytes());
    validate_capsule_for_kind(&sealed, &policy).expect("sealed diagnostic capsule is valid");
}
