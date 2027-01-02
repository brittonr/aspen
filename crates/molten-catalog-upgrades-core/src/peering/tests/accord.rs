//! Negotiation behavior moved from the shell's bootstrap tests.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use super::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[test]
fn compatible_loopback_handshake_admits_join_with_capability() {
    let policy = NegotiationPolicy::default();
    let local = sample_handshake(
        "local",
        vec![sample_offer(OfferSpec {
            capability: "join:gossip",
            scope: "topic:updates",
        })],
        Vec::new(),
    );
    let remote = sample_handshake("remote", Vec::new(), vec![gossip_join("topic:updates")]);
    let agreement = negotiate_peers(&local, &remote, &policy).expect("negotiate");
    assert_eq!(agreement.decision, "pass");
    assert_eq!(agreement.admitted_joins.len(), 1);
    assert!(agreement.denied_joins.is_empty());
    assert_eq!(agreement.selected_features.runtime_versions, vec![policy.mandatory_runtime]);
}

#[test]
fn unsafe_downgrade_and_missing_capability_are_denied() {
    let local = sample_handshake("local", Vec::new(), Vec::new());
    let mut remote_features = sample_features();
    remote_features.preserves_boundaries = vec!["legacy-preserves".to_string()];
    let remote = handshake_value(&HandshakeValueInput {
        node_id: "remote",
        identity_ref: &ref_for("remote-identity"),
        endpoint_id: "iroh:remote",
        molten_version: "0.1.0",
        features: &remote_features,
        requested_joins: &[JoinRequest {
            kind: "docs-namespace".to_string(),
            target: "docs:private".to_string(),
            required_capability: "join:docs".to_string(),
        }],
        capability_offers: &[],
        resource_limits: &sample_limits(),
        policy_refs: &[],
        receipt_refs: &[],
    })
    .expect("remote handshake");
    let agreement = negotiate_peers(&local, &remote, &NegotiationPolicy::default()).expect("negotiate denial");
    assert_eq!(agreement.decision, "fail");
    assert_eq!(agreement.denied_joins.len(), 1);
    assert!(contains_text(&agreement.receipt_value, "unsafe-downgrade"));
}

#[test]
fn permitted_downgrade_passes_without_diagnostic() {
    let local = sample_handshake("local", Vec::new(), Vec::new());
    let mut legacy = sample_features();
    legacy.schema_identities = vec!["schema-identity-v0".to_string()];
    let remote = handshake_with_features("remote", &legacy);
    let policy = NegotiationPolicy {
        allow_security_downgrade: true,
        ..NegotiationPolicy::default()
    };
    let agreement = negotiate_peers(&local, &remote, &policy).expect("negotiate");
    assert_eq!(agreement.decision, "pass");
    assert!(agreement.selected_features.schema_identities.is_empty());
    let clean_receipt = bootstrap_receipt_value(&ReceiptValueInput {
        operation: "negotiate",
        decision: "pass",
        local_handshake_ref: &agreement.local_handshake_ref,
        remote_handshake_ref: &agreement.remote_handshake_ref,
        agreement_ref: Some(&agreement.agreement_ref),
        admitted_joins: &[],
        denied_joins: &[],
        diagnostics: &[],
    });
    assert_eq!(agreement.receipt_value, clean_receipt);
}

#[test]
fn capability_offers_do_not_grant_authority_until_join_is_admitted() {
    let local = sample_handshake(
        "local",
        vec![sample_offer(OfferSpec {
            capability: "join:jobs",
            scope: "*",
        })],
        Vec::new(),
    );
    let remote = sample_handshake("remote", Vec::new(), Vec::new());
    let agreement = negotiate_peers(&local, &remote, &NegotiationPolicy::default()).expect("negotiate");
    assert_eq!(agreement.decision, "pass");
    assert!(agreement.admitted_joins.is_empty());
    assert!(contains_text(&agreement.receipt_value, "capability-offers-not-authority"));
}

#[test]
fn denied_attenuation_does_not_admit_a_matching_join() {
    let mut offer = sample_offer(OfferSpec {
        capability: "join:gossip",
        scope: "*",
    });
    offer.attenuation = "deny".to_string();
    let local = sample_handshake("local", vec![offer], Vec::new());
    let remote = sample_handshake("remote", Vec::new(), vec![gossip_join("topic:any")]);
    let agreement = negotiate_peers(&local, &remote, &NegotiationPolicy::default()).expect("negotiate");
    assert_eq!((agreement.decision.as_str(), agreement.denied_joins.len()), ("fail", 1));
}

#[test]
fn resource_limits_are_bound_by_policy_and_peers() {
    let policy = NegotiationPolicy {
        max_inflight: 8,
        max_bytes: 1024,
        max_topics: 2,
        max_jobs: 1,
        ..NegotiationPolicy::default()
    };
    let local = sample_handshake("local", Vec::new(), Vec::new());
    let remote = sample_handshake("remote", Vec::new(), Vec::new());
    let agreement = negotiate_peers(&local, &remote, &policy).expect("negotiate");
    assert_eq!(agreement.resource_limits, ResourceLimits {
        max_inflight: 8,
        max_bytes: 1024,
        max_topics: 2,
        max_jobs: 1,
    });
}

#[test]
fn too_many_requested_joins_are_denied_by_bound() {
    let joins = (0..=256).map(|index| gossip_join(&format!("topic:{index}"))).collect();
    let local = sample_handshake("local", Vec::new(), Vec::new());
    let remote = sample_handshake("remote", Vec::new(), joins);
    let error = negotiate_peers(&local, &remote, &NegotiationPolicy::default()).expect_err("bound");
    assert_eq!(error.to_string(), "remote requested joins count 257 exceeds bound 256");
}

#[test]
fn parsed_handshake_round_trips_its_fields() {
    let offers = vec![sample_offer(OfferSpec {
        capability: "join:gossip",
        scope: "topic:updates",
    })];
    let joins = vec![gossip_join("topic:updates")];
    let value = sample_handshake("local", offers.clone(), joins.clone());
    let parsed = parse_handshake(&value).expect("parse");
    assert_eq!(parsed.handshake_ref, molten_preserves_core::build::canonical_hash(&value));
    assert_eq!((parsed.capability_offers, parsed.requested_joins), (offers, joins));
    assert_eq!((parsed.features, parsed.value), (sample_features(), value));
}

#[hegel::test(test_cases = 16)]
fn hegel_negotiation_is_deterministic_and_denied_join_is_safe(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let should_offer_capability = tc.draw(hegel::generators::booleans());
    let offers = if should_offer_capability {
        vec![sample_offer(OfferSpec {
            capability: "join:gossip",
            scope: &format!("topic:{salt}"),
        })]
    } else {
        Vec::new()
    };
    let local = sample_handshake(&format!("local-{salt}"), offers, Vec::new());
    let remote = sample_handshake(&format!("remote-{salt}"), Vec::new(), vec![gossip_join(&format!("topic:{salt}"))]);
    let first = negotiate_peers(&local, &remote, &NegotiationPolicy::default()).expect("first negotiation");
    let second = negotiate_peers(&local, &remote, &NegotiationPolicy::default()).expect("second negotiation");
    assert_eq!(first.value, second.value);
    assert_eq!(first.receipt_value, second.receipt_value);
    if should_offer_capability {
        assert_eq!((first.decision.as_str(), first.admitted_joins.len()), ("pass", 1));
    } else {
        assert_eq!((first.decision.as_str(), first.denied_joins.len()), ("fail", 1));
        assert!(first.admitted_joins.is_empty());
    }
}

fn gossip_join(target: &str) -> JoinRequest {
    JoinRequest {
        kind: "gossip-topic".to_string(),
        target: target.to_string(),
        required_capability: "join:gossip".to_string(),
    }
}

fn sample_handshake(name: &str, offers: Vec<CapabilityOffer>, joins: Vec<JoinRequest>) -> PackedValue {
    handshake_value(&HandshakeValueInput {
        node_id: name,
        identity_ref: &ref_for(&format!("identity-{name}")),
        endpoint_id: &format!("iroh:{name}"),
        molten_version: "0.1.0",
        features: &sample_features(),
        requested_joins: &joins,
        capability_offers: &offers,
        resource_limits: &sample_limits(),
        policy_refs: &[],
        receipt_refs: &[],
    })
    .expect("sample handshake")
}

fn handshake_with_features(name: &str, features: &FeatureVector) -> PackedValue {
    handshake_value(&HandshakeValueInput {
        node_id: name,
        identity_ref: &ref_for(&format!("identity-{name}")),
        endpoint_id: &format!("iroh:{name}"),
        molten_version: "0.1.0",
        features,
        requested_joins: &[],
        capability_offers: &[],
        resource_limits: &sample_limits(),
        policy_refs: &[],
        receipt_refs: &[],
    })
    .expect("handshake")
}

fn sample_features() -> FeatureVector {
    FeatureVector {
        runtime_versions: vec!["molten-runtime-v1".to_string()],
        registry_protocols: vec!["registry-v1".to_string(), "registry-v2".to_string()],
        schema_identities: vec!["schema-identity-v1".to_string()],
        preserves_boundaries: vec!["preserves-boundary-v1".to_string()],
        handler_profiles: vec!["native".to_string(), "wasm".to_string()],
        transports: vec!["iroh-gossip".to_string(), "iroh-blobs".to_string()],
        replay: true,
    }
}

struct OfferSpec<'a> {
    capability: &'a str,
    scope: &'a str,
}

fn sample_offer(spec: OfferSpec<'_>) -> CapabilityOffer {
    CapabilityOffer {
        capability: spec.capability.to_string(),
        scope: spec.scope.to_string(),
        attenuation: "scoped".to_string(),
        expires_at: Some(100),
        policy_refs: Vec::new(),
    }
}

fn sample_limits() -> ResourceLimits {
    ResourceLimits {
        max_inflight: 64,
        max_bytes: 1_048_576,
        max_topics: 8,
        max_jobs: 4,
    }
}
