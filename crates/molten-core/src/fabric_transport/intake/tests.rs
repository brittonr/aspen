use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const CONTEXT_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn observation() -> ReceiveObservation {
    ReceiveObservation {
        peer_identity: "0123456789abcdef".repeat(4),
        peer_context_ref: CONTEXT_REF.to_string(),
        service_id: "direct-stream-service".to_string(),
        alpn: "molten/direct-stream/1".to_string(),
        generation: 1,
        role: EndpointParticipantRole::Client,
    }
}

fn source(last: u8) -> ReceiveSource {
    ReceiveSource::from(core::net::Ipv4Addr::new(192, 0, 2, last))
}

fn gate(burst: u64, max_sources: usize) -> ReceiveGate {
    ReceiveGate::new(ReceiveBudget {
        burst,
        refill_ticks: 10,
        max_sources,
    })
    .expect("valid receive budget")
}

#[test]
fn budget_requires_positive_limits_and_representable_refill_horizon() {
    for budget in [
        ReceiveBudget {
            burst: 0,
            refill_ticks: 1,
            max_sources: 1,
        },
        ReceiveBudget {
            burst: 1,
            refill_ticks: 0,
            max_sources: 1,
        },
        ReceiveBudget {
            burst: 1,
            refill_ticks: 1,
            max_sources: 0,
        },
    ] {
        assert_eq!(ReceiveGate::new(budget).expect_err("zero limit").reason, ReceiveDenyReason::InvalidBudget,);
    }
    assert_eq!(
        ReceiveGate::new(ReceiveBudget {
            burst: u64::MAX,
            refill_ticks: 2,
            max_sources: 1
        })
        .expect_err("unrepresentable refill horizon")
        .reason,
        ReceiveDenyReason::BudgetOverflow,
    );
}

#[test]
fn integer_refill_preserves_fractional_ticks_and_caps_burst() {
    let mut gate = gate(2, 1);
    assert!(gate.admit_inbound(source(1), observation(), 100).is_ok());
    assert!(gate.admit_inbound(source(1), observation(), 100).is_ok());
    let denied = gate.admit_inbound(source(1), observation(), 109).expect_err("fractional interval");
    assert_eq!(denied.reason, ReceiveDenyReason::RateLimited);
    assert_eq!(denied.code(), "receive-rate-limited");
    assert_eq!(denied.retry_ticks, Some(1));
    assert!(gate.admit_inbound(source(1), observation(), 115).is_ok());
    assert_eq!(gate.admit_inbound(source(1), observation(), 119).expect_err("next interval").retry_ticks, Some(1),);
    assert!(gate.admit_inbound(source(1), observation(), 120).is_ok());
    assert!(gate.admit_inbound(source(1), observation(), 1_000).is_ok());
    assert!(gate.admit_inbound(source(1), observation(), 1_000).is_ok());
    assert_eq!(gate.admit_inbound(source(1), observation(), 1_000).expect_err("capped burst").retry_ticks, Some(10),);
}

#[test]
fn source_budget_cannot_be_reset_by_identity_service_generation_or_role() {
    let mut gate = gate(1, 2);
    let original = observation();
    assert_eq!(gate.admit_inbound(source(1), original.clone(), 0).expect("first").observation(), &original);
    let mut changed = observation();
    changed.peer_identity = "different-peer".to_string();
    changed.service_id = "different-service".to_string();
    changed.generation = 2;
    changed.role = EndpointParticipantRole::Listener;
    assert_eq!(
        gate.admit_inbound(source(1), changed, 0).expect_err("same source").reason,
        ReceiveDenyReason::RateLimited,
    );
    assert!(gate.admit_inbound(source(2), observation(), 0).is_ok());
}

#[test]
fn ipv6_hosts_share_a_prefix_but_distinct_prefixes_are_isolated() {
    let first = ReceiveSource::from("2001:db8:1:2::1".parse::<core::net::Ipv6Addr>().expect("IPv6"));
    let rotated = ReceiveSource::from("2001:db8:1:2:ffff:ffff:ffff:ffff".parse::<core::net::Ipv6Addr>().expect("IPv6"));
    let other = ReceiveSource::from("2001:db8:1:3::1".parse::<core::net::IpAddr>().expect("IP"));
    assert_eq!(first, rotated);
    assert_ne!(first, other);
    let mut gate = gate(1, 2);
    assert!(gate.admit_inbound(first, observation(), 0).is_ok());
    assert_eq!(
        gate.admit_inbound(rotated, observation(), 0).expect_err("same /64").reason,
        ReceiveDenyReason::RateLimited,
    );
    assert!(gate.admit_inbound(other, observation(), 0).is_ok());
    assert_eq!(
        ReceiveSource::from("::ffff:192.0.2.1".parse::<core::net::Ipv6Addr>().expect("mapped IPv6")),
        source(1),
    );
}

#[test]
fn saturation_never_evicts_a_source_or_refunds_its_tokens() {
    let mut gate = gate(1, 1);
    assert!(gate.admit_inbound(source(1), observation(), 0).is_ok());
    let denied = gate.admit_inbound(source(2), observation(), 1).expect_err("source registry full");
    assert_eq!(denied.reason, ReceiveDenyReason::SourceSaturated);
    assert_eq!(denied.retry_ticks, None);
    assert_eq!(
        gate.admit_inbound(source(1), observation(), 1).expect_err("original budget retained").retry_ticks,
        Some(9),
    );
    assert!(gate.admit_inbound(source(1), observation(), 10).is_ok());
    assert_eq!(
        gate.admit_inbound(source(2), observation(), 100).expect_err("no idle eviction").reason,
        ReceiveDenyReason::SourceSaturated,
    );
    assert_eq!(gate.buckets.len(), 1);
}

#[test]
fn time_is_monotonic_across_sources_and_denials() {
    let mut gate = gate(1, 2);
    assert!(gate.admit_inbound(source(1), observation(), 10).is_ok());
    assert_eq!(
        gate.admit_inbound(source(2), observation(), 9).expect_err("new source cannot rewind").reason,
        ReceiveDenyReason::BackwardsTime,
    );
    assert_eq!(gate.buckets.len(), 1);
    assert_eq!(
        gate.admit_inbound(source(1), observation(), 19).expect_err("limited").reason,
        ReceiveDenyReason::RateLimited,
    );
    assert_eq!(
        gate.admit_inbound(source(2), observation(), 18).expect_err("denial advances clock").reason,
        ReceiveDenyReason::BackwardsTime,
    );
    assert!(gate.admit_inbound(source(2), observation(), 19).is_ok());
    assert!(gate.admit_inbound(source(1), observation(), 20).is_ok());
}

#[test]
fn tick_overflow_is_a_terminal_deny_not_a_wrapped_retry() {
    let mut gate = gate(1, 1);
    assert!(gate.admit_inbound(source(1), observation(), u64::MAX - 1).is_ok());
    let denied = gate.admit_inbound(source(1), observation(), u64::MAX).expect_err("future refill unrepresentable");
    assert_eq!(denied.reason, ReceiveDenyReason::TickOverflow);
    assert_eq!(denied.retry_ticks, None);
    assert_eq!(denied.code(), "receive-tick-overflow");
}

#[test]
fn huge_elapsed_time_refills_without_intermediate_overflow() {
    let mut gate = gate(2, 1);
    assert!(gate.admit_inbound(source(1), observation(), 0).is_ok());
    assert!(gate.admit_inbound(source(1), observation(), u64::MAX).is_ok());
    assert!(gate.admit_inbound(source(1), observation(), u64::MAX).is_ok());
    assert_eq!(
        gate.admit_inbound(source(1), observation(), u64::MAX).expect_err("exhausted").reason,
        ReceiveDenyReason::TickOverflow,
    );
}

#[test]
fn malformed_observations_are_bounded_and_still_consume_budget() {
    for field in [
        ReceiveObservationField::PeerIdentity,
        ReceiveObservationField::PeerContextRef,
        ReceiveObservationField::ServiceId,
        ReceiveObservationField::Alpn,
        ReceiveObservationField::Generation,
    ] {
        let mut gate = gate(1, 1);
        let mut invalid = observation();
        match field {
            ReceiveObservationField::PeerIdentity => {
                invalid.peer_identity = "x".repeat(MAX_TRANSPORT_TEXT_BYTES + 1);
            }
            ReceiveObservationField::PeerContextRef => {
                invalid.peer_context_ref = "not-a-content-ref".to_string();
            }
            ReceiveObservationField::ServiceId => invalid.service_id = "not a token".to_string(),
            ReceiveObservationField::Alpn => invalid.alpn = "not an alpn".to_string(),
            ReceiveObservationField::Generation => invalid.generation = 0,
        }
        assert_eq!(
            gate.admit_inbound(source(1), invalid, 0).expect_err("malformed facts").reason,
            ReceiveDenyReason::InvalidObservation(field),
        );
        assert_eq!(
            gate.admit_inbound(source(1), observation(), 0).expect_err("invalid attempts charged").reason,
            ReceiveDenyReason::RateLimited,
        );
        assert!(gate.admit_inbound(source(1), observation(), 10).is_ok());
    }
}

#[test]
fn identical_budget_observations_and_ticks_reproduce_denials_and_tokens() {
    let budget = ReceiveBudget {
        burst: 2,
        refill_ticks: 7,
        max_sources: 2,
    };
    let mut first = ReceiveGate::new(budget).expect("budget");
    let mut replay = ReceiveGate::new(budget).expect("budget");
    for (host, now) in [(1, 0), (1, 0), (1, 6), (2, 6), (3, 6), (2, 5), (1, 7), (2, 20)] {
        assert_eq!(
            first.admit_inbound(source(host), observation(), now),
            replay.admit_inbound(source(host), observation(), now),
        );
    }
}
