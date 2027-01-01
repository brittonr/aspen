//! Hegel property tests for C6 causal turn indexing, `CardinalityBudget` overflow capping, and
//! `RedactionPolicy` zero-credential leakage.
// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]

fn draw_incarnation(tc: &hegel::TestCase) -> molten_dataspace_core::journal::ActorIncarnation {
    let suffix = tc.draw(hegel::generators::integers::<u32>().min_value(0).max_value(99_999));
    let generation = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(10_000));
    molten_dataspace_core::journal::ActorIncarnation::new(&format!("actor:orders/inc-{suffix}"), generation)
        .expect("valid incarnation")
}

fn draw_nonzero_parent(tc: &hegel::TestCase) -> molten_dataspace_core::journal::CausalParentRef {
    let mut raw = [0_u8; 32];
    for slot in &mut raw {
        *slot = tc.draw(hegel::generators::integers::<u8>());
    }
    if raw.iter().all(|b| *b == 0) {
        raw[0] = 1;
    }
    molten_dataspace_core::journal::CausalParentRef::from_bytes(raw).expect("non-zero causal parent ref")
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_causal_turn_indexing_roundtrip_traceparent_and_legacy_stability(tc: hegel::TestCase) {
    let has_inc = tc.draw(hegel::generators::booleans());
    let has_parent = tc.draw(hegel::generators::booleans());
    let is_sampled = tc.draw(hegel::generators::booleans());

    let legacy_cause = molten_dataspace_core::journal::RuntimeTurnCause::external("mesh-ingress");
    let legacy_bytes = molten_preserves_core::writer::encode_canonical(&legacy_cause.to_value());
    let unindexed = legacy_cause.clone().with_causal_index(None, None).expect("empty index yields base");
    assert_eq!(molten_preserves_core::writer::encode_canonical(&unindexed.to_value()), legacy_bytes);

    let inc = if has_inc { Some(draw_incarnation(&tc)) } else { None };
    let parent = if has_parent {
        Some(draw_nonzero_parent(&tc))
    } else {
        None
    };
    let indexed = legacy_cause.with_causal_index(inc.clone(), parent).expect("indexed cause");
    let encoded = molten_preserves_core::writer::encode_canonical(&indexed.to_value());
    let decoded_val =
        molten_preserves_core::reader::decode_canonical(&encoded, &molten_preserves_core::reader::DecodeLimits {
            max_bytes: 65_536,
            max_depth: 32,
            max_nodes: 4_096,
            max_container_items: 4_096,
        })
        .expect("canonical decode");
    let decoded = molten_dataspace_core::journal::RuntimeTurnCause::from_value(&decoded_val).expect("roundtrip cause");
    assert_eq!(decoded, indexed);
    assert_eq!(decoded.actor_incarnation(), inc.as_ref());
    assert_eq!(decoded.causal_parent_ref(), parent);

    if let Some(p) = parent {
        assert_eq!(molten_dataspace_core::journal::CausalParentRef::parse_content_ref(&p.to_content_ref()), Ok(p));
        let is_trace_ok = p.as_bytes()[0..16].iter().any(|b| *b != 0);
        let is_span_ok = p.as_bytes()[16..24].iter().any(|b| *b != 0);
        let sampling = if is_sampled {
            molten_dataspace_core::journal::TraceSampling::Sampled
        } else {
            molten_dataspace_core::journal::TraceSampling::Unsampled
        };
        let tp = p.to_w3c_traceparent(sampling);
        assert_eq!(tp.is_ok(), is_trace_ok && is_span_ok);
        if let Ok(header) = tp {
            assert_eq!(header.len(), 55);
            assert!(header.starts_with("00-"));
            assert!(header.ends_with(if is_sampled { "-01" } else { "-00" }));
        }
    }
    assert_eq!(
        molten_dataspace_core::journal::CausalParentRef::from_bytes([0_u8; 32]),
        Err(molten_dataspace_core::journal::RuntimeCauseIssue::ZeroCausalParentRef)
    );
    assert_eq!(
        molten_dataspace_core::journal::IndexedTurnCause::new(
            molten_dataspace_core::journal::RuntimeTurnCause::Cleanup,
            molten_dataspace_core::journal::TurnCausalIndex {
                actor_incarnation: None,
                causal_parent_ref: None,
            }
        ),
        Err(molten_dataspace_core::journal::RuntimeCauseIssue::EmptyCausalIndex)
    );
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_cardinality_budget_caps_active_series_and_folds_excess_monotonically(tc: hegel::TestCase) {
    let max_series = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(8));
    let max_values = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(5));
    let config = molten_core::fabric_observability::CardinalityBudgetConfig {
        max_series,
        max_labels_per_series: 4,
        max_label_name_bytes: 32,
        max_label_value_bytes: 64,
        max_values_per_label_key: max_values,
    };
    let mut budget = molten_core::fabric_observability::CardinalityBudget::new(config).expect("valid config");
    let burst_len = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(40));

    let mut prev_overflow = 0_u64;
    let mut first_admitted: Option<(String, String, String)> = None;
    for _ in 0..burst_len {
        let metric = format!("aspen_metric_{}", tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(3)));
        let actor = format!("actor_{}", tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(12)));
        let region = format!("r{}", tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(4)));
        let decision = budget
            .admit(&metric, &[("region", region.as_str()), ("actor", actor.as_str())])
            .expect("valid sample");
        match decision {
            molten_core::fabric_observability::CardinalityDecision::Admitted { active_series, .. } => {
                assert_eq!(active_series, budget.active_series_count());
                assert_eq!(budget.overflow_count(), prev_overflow);
                if first_admitted.is_none() {
                    first_admitted = Some((metric, actor, region));
                }
            }
            molten_core::fabric_observability::CardinalityDecision::FoldedToOverflow {
                overflow_series_key,
                overflow_count,
                ..
            } => {
                assert_eq!(overflow_series_key.metric_name, molten_core::fabric_observability::OVERFLOW_SERIES_METRIC);
                assert_eq!(overflow_count, prev_overflow.saturating_add(1));
                prev_overflow = overflow_count;
            }
        }
        assert!(budget.active_series_count() <= max_series);
        assert!(budget.distinct_values_for_label("actor") <= max_values);
        assert!(budget.distinct_values_for_label("region") <= max_values);
    }

    if let Some((metric, actor, region)) = first_admitted {
        let before_active = budget.active_series_count();
        let before_overflow = budget.overflow_count();
        let replay = budget
            .admit(&metric, &[("actor", actor.as_str()), ("region", region.as_str())])
            .expect("re-admit existing series");
        assert!(matches!(replay, molten_core::fabric_observability::CardinalityDecision::Admitted { .. }));
        assert_eq!(budget.active_series_count(), before_active);
        assert_eq!(budget.overflow_count(), before_overflow);
    }
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_redaction_policy_guarantees_zero_credential_and_raw_secret_leakage(tc: hegel::TestCase) {
    const SENSITIVE_KEYS: [&str; 6] = ["authorization", "token", "secret", "password", "private_key", "ucan"];
    const SECRET_VALUES: [&str; 5] = [
        "ucan:eyJhbGciOiJFZERTQSJ9.secretpayload",
        "eyJhbGciOiJFZERTQSJ9.jwtpayload",
        "iroh-ticket:raw-secret-endpoint-ticket",
        "/var/lib/aspen/keys/root.key",
        "-----BEGIN PRIVATE KEY-----abc123",
    ];

    let policy = molten_core::fabric_observability::RedactionPolicy::strict_default();
    let key_idx = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(SENSITIVE_KEYS.len() - 1));
    let val_idx = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(SECRET_VALUES.len() - 1));
    let suffix = tc.draw(hegel::generators::integers::<u32>().min_value(1000).max_value(999_999));
    let secret_str = format!("{}-{suffix}", SECRET_VALUES[val_idx]);
    let raw_secret = secret_str.as_bytes();

    let raw_attrs = vec![
        ("actor".to_string(), format!("actor-{suffix}")),
        (SENSITIVE_KEYS[key_idx].to_string(), secret_str.clone()),
        ("note".to_string(), secret_str.clone()),
    ];
    let unredacted_refs: Vec<(&str, &str)> = raw_attrs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert!(matches!(
        policy.verify_zero_leakage(&unredacted_refs, &[raw_secret]),
        Err(molten_core::fabric_observability::RedactionIssue::LeakageDetected { .. })
    ));

    let scrubbed = policy.redact_attributes(&raw_attrs);
    assert_eq!(scrubbed.redacted_count, 2);
    let scrubbed_refs: Vec<(&str, &str)> = scrubbed.attributes.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(policy.verify_zero_leakage(&scrubbed_refs, &[raw_secret]), Ok(()));
    assert!(scrubbed.attributes.iter().all(|(_, v)| !v.contains(&secret_str)));
}
