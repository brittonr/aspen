//! Positive and planted negative unit tests for C3 federated dataspace interest filters, atomic
//! per-facet cleanup, session-generation fencing, reconnect-before-expiry, and range-based set
//! reconciliation + signed digest anti-entropy.
// r[verify molten.remote_dataspace.live_federated_mesh_sync]

use super::*;
use crate::datum::*;
use crate::predicates::*;

fn service_record(name: &str, status: &str) -> RuntimeValue {
    RuntimeValue::new(molten_preserves_core::build::record("service", vec![
        molten_preserves_core::build::string(name),
        molten_preserves_core::build::string(status),
    ]))
}

fn secret_record(name: &str) -> RuntimeValue {
    RuntimeValue::new(molten_preserves_core::build::record("vault-secret", vec![molten_preserves_core::build::string(
        name,
    )]))
}

fn service_ready_pattern(name: &str) -> RuntimeValue {
    let pattern = RuntimePattern::record("service", vec![
        RecordPatternEntry {
            position: 0,
            pattern: Box::new(RuntimePattern::exact(RuntimeValue::string(name))),
        },
        RecordPatternEntry {
            position: 1,
            pattern: Box::new(RuntimePattern::wildcard("status")),
        },
    ]);
    RuntimeValue::new(pattern.to_value())
}

fn over_depth_record_pattern() -> RuntimeValue {
    let mut inner = RuntimePattern::wildcard("leaf");
    for level in 0..5 {
        inner = RuntimePattern::record(format!("nested-{level}"), vec![RecordPatternEntry {
            position: 0,
            pattern: Box::new(inner),
        }]);
    }
    RuntimeValue::new(inner.to_value())
}

fn assertion(
    origin: &str,
    facet: &str,
    generation: u64,
    expires: u64,
    cap: Option<&str>,
    value: RuntimeValue,
) -> FederatedAssertion {
    FederatedAssertion {
        origin_node: origin.into(),
        facet_id: facet.into(),
        lease_epoch: generation,
        lease_expires_tick: expires,
        capability_id: cap.map(str::to_owned),
        value,
    }
}

#[test]
fn interest_filter_validates_record_patterns_and_denies_over_bound_or_unauthorized_before_mutation() {
    let mut ds = FederatedDataspaceState::with_interest_policy(FederatedInterestPolicy {
        max_pattern_bytes: 512,
        max_subscriptions_per_peer: 2,
        max_assertions_per_peer: 2,
    });
    let grant_a = FederatedNamespaceGrant::scoped("node-a", "cap:svc-a", 1, 100, vec!["service".into()]);
    let grant_b = FederatedNamespaceGrant::scoped("node-b", "cap:svc-b", 1, 100, vec!["service".into()]);

    // Admitted record-pattern subscription matches `<service "db" "ready">`.
    ds.apply_observe_authorized(&grant_a, FederatedObserver {
        observer_node: "node-a".into(),
        facet_id: "watch-db".into(),
        pattern: service_ready_pattern("db"),
    })
    .expect("valid scoped record pattern admitted");
    let notes = ds
        .apply_assert_authorized(
            &grant_b,
            assertion("node-b", "db-facet", 1, 50, Some("cap:svc-b"), service_record("db", "ready")),
        )
        .expect("authorized service assertion admitted");
    assert_eq!(notes.len(), 1);

    // Planted negative: over-depth record pattern (> 4 levels) denied fail-closed.
    let err = ds
        .apply_observe(FederatedObserver {
            observer_node: "node-a".into(),
            facet_id: "too-deep".into(),
            pattern: over_depth_record_pattern(),
        })
        .expect_err("depth 5 pattern must be rejected");
    assert!(matches!(err, FederatedDataspaceError::InvalidInterestPattern { .. }));

    // Planted negative: over-byte pattern denied fail-closed.
    let huge = RuntimeValue::string("x".repeat(600));
    let err = ds
        .apply_observe(FederatedObserver {
            observer_node: "node-a".into(),
            facet_id: "too-big".into(),
            pattern: huge,
        })
        .expect_err("oversized pattern must be rejected");
    assert!(matches!(err, FederatedDataspaceError::PatternExceededBounds { .. }));

    // Planted negative: unauthorized namespace assert and wildcard observe denied with zero mutation.
    let assertions_before = ds.assertions().len();
    let observers_before = ds.observers().len();
    let err = ds
        .apply_assert_authorized(
            &grant_b,
            assertion("node-b", "db-facet", 1, 50, Some("cap:svc-b"), secret_record("root-key")),
        )
        .expect_err("out-of-scope namespace must be denied");
    assert!(matches!(err, FederatedDataspaceError::UnauthorizedOperation { action: "assert", .. }));
    let err = ds
        .apply_observe_authorized(&grant_a, FederatedObserver {
            observer_node: "node-a".into(),
            facet_id: "wild".into(),
            pattern: RuntimeValue::new(RuntimePattern::wildcard("all").to_value()),
        })
        .expect_err("wildcard observe must be denied for namespace-scoped grant");
    assert!(matches!(err, FederatedDataspaceError::UnauthorizedOperation { action: "observe", .. }));
    assert_eq!(ds.assertions().len(), assertions_before);
    assert_eq!(ds.observers().len(), observers_before);

    // Planted negative: per-peer subscription quota enforced.
    ds.apply_observe_authorized(&grant_a, FederatedObserver {
        observer_node: "node-a".into(),
        facet_id: "watch-cache".into(),
        pattern: service_ready_pattern("cache"),
    })
    .expect("second subscription fits quota");
    let err = ds
        .apply_observe_authorized(&grant_a, FederatedObserver {
            observer_node: "node-a".into(),
            facet_id: "watch-third".into(),
            pattern: service_ready_pattern("queue"),
        })
        .expect_err("third subscription must exceed per-peer quota");
    assert_eq!(err, FederatedDataspaceError::CapacityExceeded("peer-observers"));
}

#[test]
fn per_facet_cleanup_is_atomic_leaves_sibling_facets_intact_and_fences_old_sessions() {
    let mut ds = FederatedDataspaceState::new();
    ds.apply_observe(FederatedObserver {
        observer_node: "node-a".into(),
        facet_id: "obs".into(),
        pattern: RuntimeValue::new(RuntimePattern::wildcard("any").to_value()),
    })
    .expect("register observer");

    // Peer B has two sibling facets: `facet-db` and `facet-cache`.
    ds.apply_assert(assertion("node-b", "facet-db", 2, 100, Some("cap:db"), service_record("db", "ready")))
        .expect("assert db 1");
    ds.apply_assert(assertion("node-b", "facet-db", 2, 100, Some("cap:db"), service_record("db-ro", "ready")))
        .expect("assert db 2");
    ds.apply_assert(assertion("node-b", "facet-cache", 2, 100, Some("cap:cache"), service_record("cache", "ready")))
        .expect("assert cache sibling");

    // Atomic per-facet disconnect on `facet-db` retracts both db assertions in one Cleanup turn
    // while leaving `facet-cache` intact.
    let report = ds
        .apply_facet_cleanup(FacetCleanupInput::Disconnect {
            origin_node: "node-b".into(),
            facet_id: "facet-db".into(),
            session_generation: 2,
        })
        .expect("facet disconnect cleanup");
    assert_eq!(report.turn_cause, crate::journal::causality::RuntimeTurnCause::Cleanup);
    assert_eq!(report.retracted_keys.len(), 2);
    assert_eq!(report.fenced_through_generation, Some(2));
    assert_eq!(report.notifications.len(), 2);
    assert_eq!(ds.assertions().len(), 1, "sibling facet-cache must remain live");

    // Stale generation 2 replay on `facet-db` is fenced and rejected.
    let stale_err = ds
        .apply_assert(assertion("node-b", "facet-db", 2, 120, Some("cap:db"), service_record("db", "ready")))
        .expect_err("stale generation 2 must be fenced");
    assert!(matches!(stale_err, FederatedDataspaceError::StaleLeaseEpoch {
        min_epoch: 3,
        presented_epoch: 2,
        ..
    }));

    // Reconnect-before-expiry handoff on `facet-cache` advances generation 2 -> 3 atomically.
    let handoff = ds
        .handoff_facet_session("node-b", "facet-cache", 3, vec![assertion(
            "node-b",
            "facet-cache",
            3,
            200,
            Some("cap:cache"),
            service_record("cache-v2", "ready"),
        )])
        .expect("reconnect-before-expiry handoff");
    assert_eq!(handoff.turn_cause, crate::journal::causality::RuntimeTurnCause::Cleanup);
    assert_eq!(handoff.retracted_stale_keys.len(), 1);
    assert_eq!(handoff.admitted_count, 1);

    // Delayed old-generation frame (gen 2) on `facet-cache` is rejected after handoff.
    let old_gen_err = ds
        .apply_assert(assertion("node-b", "facet-cache", 2, 180, Some("cap:cache"), service_record("cache", "ready")))
        .expect_err("delayed gen 2 frame must be fenced after gen 3 handoff");
    assert!(matches!(old_gen_err, FederatedDataspaceError::StaleLeaseEpoch {
        min_epoch: 3,
        presented_epoch: 2,
        ..
    }));

    // AuthorityRevoked per-facet cleanup atomically retracts `facet-cache` and blocks resurrection.
    let revoke_report = ds
        .apply_facet_cleanup(FacetCleanupInput::AuthorityRevoked {
            origin_node: "node-b".into(),
            facet_id: "facet-cache".into(),
            revocation_epoch: 3,
            capability_id: Some("cap:cache".into()),
            revoked_by_node: "node-a".into(),
            revoked_at_tick: 15,
            reason: "grant revoked".into(),
        })
        .expect("authority revocation cleanup");
    assert_eq!(revoke_report.turn_cause, crate::journal::causality::RuntimeTurnCause::Cleanup);
    assert_eq!(revoke_report.retracted_keys.len(), 1);
    assert!(ds.assertions().is_empty());
}

#[test]
fn range_bisection_and_signed_digest_anti_entropy_converge_across_asymmetric_partition_and_revocation() {
    let secret = b"cluster-test-mac-secret";
    let mut node_a = FederatedDataspaceState::new();
    let mut node_b = FederatedDataspaceState::new();

    // Seed 18 shared assertions (> MAX_RECONCILE_LEAF_ITEMS) so bisection splits ranges.
    for idx in 0..18u32 {
        let a = assertion("node-c", "svc", 1, 500, Some("cap:c"), service_record(&format!("svc-{idx:02}"), "ready"));
        node_a.apply_assert(a.clone()).expect("seed a");
        node_b.apply_assert(a).expect("seed b");
    }

    // Asymmetric partition: B adds 2 new assertions and revokes one; A adds 1 and expires a facet.
    node_b
        .apply_assert(assertion("node-b", "db", 1, 500, Some("cap:db"), service_record("db", "ready")))
        .expect("b db");
    let doomed = assertion("node-b", "tmp", 1, 500, Some("cap:tmp"), service_record("ephemeral", "ready"));
    node_a.apply_assert(doomed.clone()).expect("a sees ephemeral before revocation");
    node_b.apply_assert(doomed).expect("b sees ephemeral");
    node_b
        .apply_facet_cleanup(FacetCleanupInput::AuthorityRevoked {
            origin_node: "node-b".into(),
            facet_id: "tmp".into(),
            revocation_epoch: 1,
            capability_id: Some("cap:tmp".into()),
            revoked_by_node: "node-b".into(),
            revoked_at_tick: 10,
            reason: "revoked during partition".into(),
        })
        .expect("b revokes tmp");

    // Signed digest check: valid MAC passes, tampered digest fails closed.
    let digest_b = node_b.anti_entropy_digest("node-b");
    let sig = compute_digest_mac(secret, "key-node-b", &digest_b.canonical_signing_bytes());
    let signed = SignedAntiEntropyDigest {
        digest: digest_b,
        signer_key_id: "key-node-b".into(),
        signature: sig,
    };
    signed
        .verify_with(|key_id, payload, sig| compute_digest_mac(secret, key_id, payload) == sig)
        .expect("valid signed digest verifies");
    let mut tampered = signed.clone();
    tampered.digest.assertion_count += 1;
    let sig_err = tampered
        .verify_with(|key_id, payload, sig| compute_digest_mac(secret, key_id, payload) == sig)
        .expect_err("tampered digest must fail signature check");
    assert!(matches!(sig_err, FederatedDataspaceError::InvalidAntiEntropySignature { .. }));

    // Reconcile A <-> B: must bisect (split_count > 0), converge, and NOT resurrect `ephemeral`.
    let report = reconcile_pair_deterministic(&mut node_a, &mut node_b).expect("reconcile a and b");
    assert!(report.converged, "replicas must converge deterministically");
    assert!(report.split_count > 0, "range bisection must split sets larger than leaf size");
    assert_eq!(node_a.assertions().len(), node_b.assertions().len());
    assert_eq!(node_a.assertions().len(), 19, "18 shared + db, minus revoked ephemeral");
    assert!(
        !node_a.assertions().values().any(|a| a.value == service_record("ephemeral", "ready")),
        "revoked assertion must not resurrect during catch-up"
    );
    assert!(
        node_a.assertions().values().any(|a| a.value == service_record("db", "ready")),
        "live assertion from partitioned peer must converge"
    );
}
