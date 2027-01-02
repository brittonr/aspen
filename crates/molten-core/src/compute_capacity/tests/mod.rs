use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod accounting;
mod ownership;
mod placement;
mod release;

fn pool(id: &str, kind: PoolKind, total: u64, free: Option<u64>, includes: bool) -> Pool {
    Pool {
        id: id.into(),
        kind,
        authority_id: format!("authority-{id}"),
        total,
        allocatable: total,
        observed_used: None,
        observed_free: free,
        is_observation_debited: includes,
    }
}

fn offer(host: &str, unified: bool) -> Offer {
    let memory = if unified { "shared-memory" } else { "device-memory" };
    let res = Offer {
        schema: OFFER_SCHEMA.into(),
        host_id: host.into(),
        host_incarnation: "host-1".into(),
        device_incarnation: "device-1".into(),
        provider_profile_ref: "provider-v1".into(),
        source_profile_ref: "source-v1".into(),
        revision: 1,
        topology_generation: 1,
        observed_at: 10,
        observation_charge_cursor: None,
        expires_at: 100,
        health: Health::Healthy,
        label_authority: crate::fabric_membership::LabelAuthority::Authoritative,
        compatibility: Compatibility {
            backend: Some("backend-a".into()),
            runtime: Some(if unified { "unified" } else { "cuda" }.into()),
            architecture: Some("arch-a".into()),
            topology: Some("single".into()),
            qualification_refs: vec!["qualified-profile".into()],
        },
        pools: vec![
            pool(
                memory,
                if unified {
                    PoolKind::UnifiedMemoryBytes
                } else {
                    PoolKind::DedicatedMemoryBytes
                },
                100,
                Some(100),
                false,
            ),
            pool("chip", PoolKind::Chips, 1, Some(1), false),
        ],
        views: vec![View {
            id: "device".into(),
            device_id: "opaque-device".into(),
            partition_id: None,
            granularity: Granularity::MmioBundle,
            backing_pools: vec![memory.into(), "chip".into()],
            is_grouping_enforced: true,
        }],
    };
    debug_assert_eq!(res.host_id, host);
    debug_assert_eq!(res.pools.len(), 2);
    res
}

struct TestRequest<'a> {
    host: &'a str,
    operation: &'a str,
    memory: &'a str,
    amount: u64,
}

fn input(spec: TestRequest<'_>) -> ReservationInput {
    ReservationInput {
        host_id: spec.host.into(),
        host_incarnation: "host-1".into(),
        device_incarnation: "device-1".into(),
        offer_revision: 1,
        topology_generation: 1,
        now: 20,
        view_id: "device".into(),
        granularity: Granularity::MmioBundle,
        compatibility: RequiredCompatibility {
            backend: Some("backend-a".into()),
            runtime: Some(if spec.host == "host-b" { "unified" } else { "cuda" }.into()),
            architecture: Some("arch-a".into()),
            topology: Some("single".into()),
        },
        minimum_label_authority: crate::fabric_membership::LabelAuthority::Authoritative,
        consumer_id: format!("consumer-{}", spec.operation),
        operation_id: spec.operation.into(),
        attempt_id: format!("attempt-{}", spec.operation),
        owner_generation: 1,
        grant_ref: format!("grant-{}", spec.operation),
        grant: GrantFacts {
            grant_ref: format!("grant-{}", spec.operation),
            consumer_id: format!("consumer-{}", spec.operation),
            is_valid: true,
            is_revoked: false,
            expires_at: 80,
        },
        claims: vec![
            Claim {
                pool_id: spec.memory.into(),
                quantity: spec.amount,
            },
            Claim {
                pool_id: "chip".into(),
                quantity: 1,
            },
        ],
        serving_allocation_id: None,
        kind: AllocationKind::Execution,
    }
}

fn two_hosts() -> CapacityState {
    let state = observe(&CapacityState::default(), offer("host-a", false)).unwrap();
    observe(&state, offer("host-b", true)).unwrap()
}

fn reserved(state: &CapacityState, input: &ReservationInput) -> CapacityState {
    let result = reserve(state, input);
    assert!(matches!(result.decision, ReservationOutcome::Reserved { .. }), "{:?}", result.decision);
    result.state
}

fn owner(id: &str) -> OwnerInput {
    OwnerInput {
        allocation_id: id.into(),
        consumer_id: format!("consumer-{id}"),
        owner_generation: 1,
    }
}

fn evidence(id: &str) -> BackendReleaseEvidence {
    BackendReleaseEvidence {
        allocation_id: id.into(),
        owner_generation: 1,
        backend_ref: "stop-ack".into(),
        is_released: true,
        enforcement: EnforcementStrength::BackendAcknowledged,
    }
}
