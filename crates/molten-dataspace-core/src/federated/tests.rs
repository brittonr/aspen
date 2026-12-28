//! Unit tests for federated Synit/SAM dataspace lease retraction and revocation tombstones.

use super::*;
use crate::datum::*;
use crate::predicates::*;

fn service_val(service: &str, host: &str) -> RuntimeValue {
    RuntimeValue::new(molten_preserves_core::build::record("service-ready", vec![
        molten_preserves_core::build::string(service),
        molten_preserves_core::build::string(host),
    ]))
}

fn wildcard_pattern() -> RuntimeValue {
    RuntimeValue::new(RuntimePattern::wildcard("any").to_value())
}

#[test]
fn federated_dataspace_retracts_all_facets_atomically_on_peer_disconnect_and_lease_expiry() {
    let mut ds = FederatedDataspaceState::new();

    let initial_obs = ds
        .apply_observe(FederatedObserver {
            observer_node: "aspen1".into(),
            facet_id: "monitor".into(),
            pattern: wildcard_pattern(),
        })
        .expect("register observer");
    assert!(initial_obs.is_empty());

    let v_a = service_val("build-cache", "aspen3");
    let v_b = service_val("gpu-worker", "aspen3");
    let shared = service_val("shared-dns", "cluster");

    let n1 = ds
        .apply_assert(FederatedAssertion {
            origin_node: "aspen3".into(),
            facet_id: "facet-1".into(),
            lease_epoch: 1,
            lease_expires_tick: 100,
            capability_id: None,
            value: v_a.clone(),
        })
        .expect("assert v_a");
    assert_eq!(n1.len(), 1);
    ds.apply_assert(FederatedAssertion {
        origin_node: "aspen3".into(),
        facet_id: "facet-2".into(),
        lease_epoch: 1,
        lease_expires_tick: 100,
        capability_id: None,
        value: v_b.clone(),
    })
    .expect("assert v_b");

    ds.apply_assert(FederatedAssertion {
        origin_node: "aspen3".into(),
        facet_id: "facet-3".into(),
        lease_epoch: 1,
        lease_expires_tick: 100,
        capability_id: None,
        value: shared.clone(),
    })
    .expect("aspen3 assert shared");
    ds.apply_assert(FederatedAssertion {
        origin_node: "aspen2".into(),
        facet_id: "dns".into(),
        lease_epoch: 1,
        lease_expires_tick: 50,
        capability_id: None,
        value: shared.clone(),
    })
    .expect("aspen2 assert shared");

    let disconnect_notes = ds.retract_peer_session("aspen3");
    assert_eq!(disconnect_notes.len(), 2);
    assert!(disconnect_notes.iter().all(|n| matches!(
        n,
        FederatedNotification::Retracted {
            observer_node,
            reason: RetractionReason::PeerSessionDisconnected,
            ..
        } if observer_node == "aspen1"
    )));
    assert_eq!(ds.assertions().len(), 1);

    assert!(matches!(
        ds.apply_assert(FederatedAssertion {
            origin_node: "aspen3".into(),
            facet_id: "facet-1".into(),
            lease_epoch: 1,
            lease_expires_tick: 100,
            capability_id: None,
            value: v_a,
        }),
        Err(FederatedDataspaceError::StaleLeaseEpoch {
            min_epoch: 2,
            presented_epoch: 1,
            ..
        })
    ));

    let expiry_notes = ds.expire_leases(50).expect("expire leases at tick 50");
    assert_eq!(expiry_notes.len(), 1);
    assert!(matches!(
        &expiry_notes[0],
        FederatedNotification::Retracted {
            observer_node,
            origin_node,
            value,
            reason: RetractionReason::LeaseExpired,
            ..
        } if observer_node == "aspen1" && origin_node == "aspen2" && *value == shared
    ));
    assert!(ds.assertions().is_empty());
}

#[test]
fn federated_dataspace_revocation_tombstones_block_stale_gossip_resurrection() {
    let mut ds = FederatedDataspaceState::new();
    ds.apply_observe(FederatedObserver {
        observer_node: "aspen1".into(),
        facet_id: "security-watch".into(),
        pattern: wildcard_pattern(),
    })
    .expect("observe");

    let cap_assertion = FederatedAssertion {
        origin_node: "aspen2".into(),
        facet_id: "delegate-1".into(),
        lease_epoch: 3,
        lease_expires_tick: 500,
        capability_id: Some("cap:vault-read-01".into()),
        value: service_val("vault-grant", "aspen2"),
    };
    ds.apply_assert(cap_assertion.clone()).expect("initial capability assert");

    let revoke_notes = ds
        .apply_revocation(RevocationTombstone {
            subject: RevocationSubject::Capability("cap:vault-read-01".into()),
            revocation_epoch: 5,
            revoked_by_node: "aspen1".into(),
            revoked_at_tick: 20,
            reason: "key compromised".into(),
        })
        .expect("apply revocation");
    assert!(revoke_notes.iter().any(|n| matches!(n, FederatedNotification::Retracted {
        reason: RetractionReason::RevocationTombstone,
        ..
    })));
    assert!(revoke_notes.iter().any(|n| matches!(n, FederatedNotification::Revoked {
        revocation_epoch: 5,
        retracted_count: 1,
        ..
    })));
    assert!(ds.assertions().is_empty());

    assert!(matches!(
        ds.apply_revocation(RevocationTombstone {
            subject: RevocationSubject::Capability("cap:vault-read-01".into()),
            revocation_epoch: 4,
            revoked_by_node: "aspen3".into(),
            revoked_at_tick: 15,
            reason: "stale".into(),
        }),
        Err(FederatedDataspaceError::StaleRevocationEpoch {
            current_epoch: 5,
            presented_epoch: 4,
            ..
        })
    ));

    let mut forged_replay = cap_assertion.clone();
    forged_replay.lease_epoch = 99;
    let report = ds.merge_gossip(vec![], vec![cap_assertion, forged_replay]).expect("merge gossip");
    assert_eq!(report.assertions_accepted, 0);
    assert_eq!(report.assertions_rejected.len(), 2);
    assert!(
        report
            .assertions_rejected
            .iter()
            .all(|(_, err)| matches!(err, FederatedDataspaceError::RevokedByTombstone { .. }))
    );
    assert!(ds.assertions().is_empty());
}

#[test]
fn federated_dataspace_blocks_u64_max_replay_after_disconnect_and_fails_closed_on_tombstone_overflow() {
    let mut ds = FederatedDataspaceState::new();
    let max_epoch_assertion = FederatedAssertion {
        origin_node: "aspen3".into(),
        facet_id: "facet-max".into(),
        lease_epoch: u64::MAX,
        lease_expires_tick: 500,
        capability_id: None,
        value: service_val("edge-svc", "aspen3"),
    };
    ds.apply_assert(max_epoch_assertion.clone()).expect("assert at u64::MAX");
    let notes = ds.retract_peer_session("aspen3");
    assert!(notes.is_empty());
    assert_eq!(ds.peer_retracted_through_epoch("aspen3"), Some(u64::MAX));

    assert!(matches!(
        ds.apply_assert(max_epoch_assertion),
        Err(FederatedDataspaceError::StaleLeaseEpoch {
            presented_epoch: u64::MAX,
            ..
        })
    ));
    assert!(ds.assertions().is_empty());

    for idx in 0..MAX_REVOCATION_TOMBSTONES {
        ds.apply_revocation(RevocationTombstone {
            subject: RevocationSubject::Capability(format!("cap:fill-{idx}")),
            revocation_epoch: 1,
            revoked_by_node: "aspen1".into(),
            revoked_at_tick: 1,
            reason: "fill".into(),
        })
        .expect("fill tombstone");
    }

    let overflow_tombstone = RevocationTombstone {
        subject: RevocationSubject::Capability("cap:revoked-overflow".into()),
        revocation_epoch: 1,
        revoked_by_node: "aspen1".into(),
        revoked_at_tick: 2,
        reason: "compromised".into(),
    };
    let revoked_assertion = FederatedAssertion {
        origin_node: "aspen2".into(),
        facet_id: "facet-revoked".into(),
        lease_epoch: 1,
        lease_expires_tick: 500,
        capability_id: Some("cap:revoked-overflow".into()),
        value: service_val("compromised-svc", "aspen2"),
    };
    let err = ds
        .merge_gossip(vec![overflow_tombstone], vec![revoked_assertion])
        .expect_err("tombstone overflow must fail batch closed");
    assert_eq!(err, FederatedDataspaceError::CapacityExceeded("tombstones"));
    assert!(ds.assertions().is_empty(), "batch assertion must NOT be admitted on tombstone overflow");
}
