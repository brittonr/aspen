//! Unit tests for federated Synit/SAM dataspace lease retraction and revocation tombstones.

#![cfg(test)]

use super::*;
use crate::datum::*;
use crate::predicates::*;

struct ServiceVal<'a> {
    service: &'a str,
    host: &'a str,
}

fn service_val(spec: ServiceVal<'_>) -> RuntimeValue {
    RuntimeValue::new(molten_preserves_core::build::record("service-ready", vec![
        molten_preserves_core::build::string(spec.service),
        molten_preserves_core::build::string(spec.host),
    ]))
}

fn wildcard_pattern() -> RuntimeValue {
    RuntimeValue::new(RuntimePattern::wildcard("any").to_value())
}

fn assert_service(ds: &mut FederatedState, peer: (&str, &str), expires: u64, value: RuntimeValue) -> usize {
    ds.apply_assert(FederatedAssertion {
        origin_node: peer.0.into(),
        facet_id: peer.1.into(),
        lease_epoch: 1,
        lease_expires_tick: expires,
        capability_id: None,
        value,
    })
    .expect("assert service")
    .len()
}

#[test]
fn federated_state_retracts_all_facets_atomically_on_peer_disconnect_and_lease_expiry() {
    let mut ds = FederatedState::new();
    let initial_obs = ds
        .apply_observe(FederatedObserver {
            observer_node: "aspen1".into(),
            facet_id: "monitor".into(),
            pattern: wildcard_pattern(),
        })
        .expect("register observer");
    assert!(initial_obs.is_empty());

    let v_a = service_val(ServiceVal {
        service: "build-cache",
        host: "aspen3",
    });
    let v_b = service_val(ServiceVal {
        service: "gpu-worker",
        host: "aspen3",
    });
    let shared = service_val(ServiceVal {
        service: "shared-dns",
        host: "cluster",
    });

    assert_eq!(assert_service(&mut ds, ("aspen3", "facet-1"), 100, v_a.clone()), 1);
    assert_service(&mut ds, ("aspen3", "facet-2"), 100, v_b);
    assert_service(&mut ds, ("aspen3", "facet-3"), 100, shared.clone());
    assert_service(&mut ds, ("aspen2", "dns"), 50, shared.clone());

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
        Err(FederatedError::StaleLeaseEpoch {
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
fn federated_state_revocation_tombstones_block_stale_gossip_resurrection() {
    let mut ds = FederatedState::new();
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
        value: service_val(ServiceVal {
            service: "vault-grant",
            host: "aspen2",
        }),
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
        Err(FederatedError::StaleRevocationEpoch {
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
            .all(|(_, err)| matches!(err, FederatedError::RevokedByTombstone { .. }))
    );
    assert!(ds.assertions().is_empty());
}

#[test]
fn federated_state_blocks_u64_max_replay_after_disconnect_and_fails_closed_on_tombstone_overflow() {
    let mut ds = FederatedState::new();
    let max_epoch_assertion = FederatedAssertion {
        origin_node: "aspen3".into(),
        facet_id: "facet-max".into(),
        lease_epoch: u64::MAX,
        lease_expires_tick: 500,
        capability_id: None,
        value: service_val(ServiceVal {
            service: "edge-svc",
            host: "aspen3",
        }),
    };
    ds.apply_assert(max_epoch_assertion.clone()).expect("assert at u64::MAX");
    let notes = ds.retract_peer_session("aspen3");
    assert!(notes.is_empty());
    assert_eq!(ds.peer_retracted_through_epoch("aspen3"), Some(u64::MAX));

    assert!(matches!(
        ds.apply_assert(max_epoch_assertion),
        Err(FederatedError::StaleLeaseEpoch {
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
        value: service_val(ServiceVal {
            service: "compromised-svc",
            host: "aspen2",
        }),
    };
    let err = ds
        .merge_gossip(vec![overflow_tombstone], vec![revoked_assertion])
        .expect_err("tombstone overflow must fail batch closed");
    assert_eq!(err, FederatedError::CapacityExceeded("tombstones"));
    assert!(ds.assertions().is_empty(), "batch assertion must NOT be admitted on tombstone overflow");
}
