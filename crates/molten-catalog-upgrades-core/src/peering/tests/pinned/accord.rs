//! Bootstrap input, handshake, agreement, and bootstrap receipt refs.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use crate::peering::tests::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const LOCAL_HANDSHAKE: &str = "blake3:e3e557f9707646b60e90d06fa9570609c338a662e736a930466a0a7262baa40f";
const REMOTE_HANDSHAKE: &str = "blake3:a838c8068ebb8407673a1670bf80fe7febef084ea57a028d464b3aa260821ed2";
const DOWNGRADED_HANDSHAKE: &str = "blake3:1060dd5942d310ae69bacaab84e4aa94dba1e8bac2b36be53caf060c86d3181c";
const SELECTED: &str = "FeatureVector { runtime_versions: [\"molten-runtime-v1\"], registry_protocols: [\"registry-v2\"], \
                        schema_identities: [\"schema-identity-v1\"], preserves_boundaries: [\"preserves-boundary-v1\"], \
                        handler_profiles: [\"native\"], transports: [\"iroh-blobs\"], replay: false }";
const SELECTED_DOWNGRADE: &str = "FeatureVector { runtime_versions: [\"molten-runtime-v1\"], registry_protocols: \
                                  [\"registry-v2\"], schema_identities: [\"schema-identity-v1\"], \
                                  preserves_boundaries: [], handler_profiles: [\"native\"], transports: \
                                  [\"iroh-blobs\"], replay: false }";

/// Agreement ref, receipt ref, decision, local and remote handshake refs, admitted and denied
/// join counts.
type AgreementPins<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str, usize, usize);

#[test]
fn bootstrap_input_and_handshakes_match_the_shell() {
    let input = BootstrapInput {
        kind: "seed".to_string(),
        peer: "peer:alpha".to_string(),
        endpoint_id: "iroh:alpha".to_string(),
        provenance_ref: ref_for("provenance"),
        policy_refs: vec![ref_for("policy-a"), ref_for("policy-b")],
    };
    assert_eq!(
        canonical_hash(&bootstrap_input_value(&input).expect("input")),
        "blake3:2fb10d122fe74c023341e0941d88573c0a4ea3f625341e81461cf3e1864a6b04"
    );
    assert_eq!(canonical_hash(&local_handshake()), LOCAL_HANDSHAKE);
    let remote = remote_handshake(&remote_features());
    assert_eq!(canonical_hash(&remote), REMOTE_HANDSHAKE);
    let parsed = parse_handshake(&remote).expect("parse");
    assert_eq!(parsed.handshake_ref, REMOTE_HANDSHAKE);
    assert_eq!(parsed.capability_offers, vec![offer(
        OfferSpec {
            capability: "join:blobs",
            scope: "blobs:public",
            attenuation: "scoped"
        },
        Some(7)
    )]);
}

#[test]
fn mixed_negotiation_matches_the_shell() {
    let agreement =
        negotiate_peers(&local_handshake(), &remote_handshake(&remote_features()), &NegotiationPolicy::default())
            .expect("negotiate");
    assert_agreement(
        &agreement,
        (
            "blake3:091a64c6fa16b3192f9fdf8b8eb7f1c2c3e28d5c11d18b7cacd9967b56433f60",
            "blake3:b92da718f437c24c07a3359f074884d6690de50ad52654397e29727207763b22",
            "fail",
            LOCAL_HANDSHAKE,
            REMOTE_HANDSHAKE,
            2,
            1,
        ),
    );
    assert_eq!(format!("{:?}", agreement.selected_features), SELECTED);
    assert_eq!(agreement.resource_limits, limits(1));
}

#[test]
fn downgraded_negotiation_matches_the_shell() {
    let downgraded = remote_handshake(&downgraded_features());
    let agreement = negotiate_peers(&local_handshake(), &downgraded, &NegotiationPolicy::default()).expect("negotiate");
    assert_agreement(
        &agreement,
        (
            "blake3:291845e84b119ba2877f4a0df00885093b4180e1c48d250418c9e173989617ea",
            "blake3:3e964ca8c23f640e68c6abcbe4db709c101a6ea10f4bbe62c5504053b4e9e748",
            "fail",
            LOCAL_HANDSHAKE,
            DOWNGRADED_HANDSHAKE,
            2,
            1,
        ),
    );
    assert_eq!(format!("{:?}", agreement.selected_features), SELECTED_DOWNGRADE);
}

#[test]
fn permissive_negotiation_matches_the_shell() {
    let policy = NegotiationPolicy {
        allow_security_downgrade: true,
        max_bytes: 1000,
        ..NegotiationPolicy::default()
    };
    let downgraded = remote_handshake(&downgraded_features());
    let agreement = negotiate_peers(&downgraded, &local_handshake(), &policy).expect("negotiate");
    assert_agreement(
        &agreement,
        (
            "blake3:1239c9fbb8f631bdd3d19d86ddd5db0cc41725a72f39101d7f52d4327de0915e",
            "blake3:427af84ca726314e63da45adb6cf6df8b9125620eaa40097c2e76ae6189478f4",
            "pass",
            DOWNGRADED_HANDSHAKE,
            LOCAL_HANDSHAKE,
            0,
            0,
        ),
    );
    assert_eq!(agreement.resource_limits.max_bytes, 1000);
}

#[test]
fn agreement_free_bootstrap_receipt_matches_the_shell() {
    let receipt = bootstrap_receipt_value(&ReceiptValueInput {
        operation: "reject",
        decision: "fail",
        local_handshake_ref: &ref_for("local"),
        remote_handshake_ref: &ref_for("remote"),
        agreement_ref: None,
        admitted_joins: &[],
        denied_joins: &[join(JoinSpec {
            kind: "raft",
            target: "raft:voter",
            capability: "join:raft",
        })],
        diagnostics: &["no-agreement".to_string()],
    });
    assert_eq!(canonical_hash(&receipt), "blake3:e07e53b98eb0022ffbb9e4724f6ff4630bdc51dec5dc812d9d47544e0fbe56a1");
}

fn assert_agreement(agreement: &PeerAgreement, expected: AgreementPins<'_>) {
    let actual = (
        agreement.agreement_ref.as_str(),
        agreement.receipt_ref.as_str(),
        agreement.decision.as_str(),
        agreement.local_handshake_ref.as_str(),
        agreement.remote_handshake_ref.as_str(),
        agreement.admitted_joins.len(),
        agreement.denied_joins.len(),
    );
    assert_eq!(actual, expected);
    assert_eq!(canonical_hash(&agreement.value), agreement.agreement_ref);
    assert_eq!(canonical_hash(&agreement.receipt_value), agreement.receipt_ref);
}

pub(super) fn features() -> FeatureVector {
    FeatureVector {
        runtime_versions: vec!["molten-runtime-v1".to_string(), "molten-runtime-v0".to_string()],
        registry_protocols: vec!["registry-v1".to_string(), "registry-v2".to_string()],
        schema_identities: vec!["schema-identity-v1".to_string()],
        preserves_boundaries: vec!["preserves-boundary-v1".to_string()],
        handler_profiles: vec!["wasm".to_string(), "native".to_string()],
        transports: vec!["iroh-gossip".to_string(), "iroh-blobs".to_string()],
        replay: true,
    }
}

pub(super) fn remote_features() -> FeatureVector {
    FeatureVector {
        registry_protocols: vec![
            "registry-v3".to_string(),
            "registry-v2".to_string(),
            "registry-v1".to_string(),
        ],
        handler_profiles: vec!["native".to_string(), "native".to_string(), "python".to_string()],
        transports: vec!["iroh-blobs".to_string(), "tcp".to_string()],
        replay: false,
        ..features()
    }
}

fn downgraded_features() -> FeatureVector {
    FeatureVector {
        preserves_boundaries: vec!["legacy-preserves".to_string()],
        ..remote_features()
    }
}

pub(super) struct OfferSpec<'a> {
    pub(super) capability: &'a str,
    pub(super) scope: &'a str,
    pub(super) attenuation: &'a str,
}

pub(super) struct JoinSpec<'a> {
    pub(super) kind: &'a str,
    pub(super) target: &'a str,
    pub(super) capability: &'a str,
}

pub(super) fn offer(spec: OfferSpec<'_>, expires_at: Option<u64>) -> CapabilityOffer {
    CapabilityOffer {
        capability: spec.capability.to_string(),
        scope: spec.scope.to_string(),
        attenuation: spec.attenuation.to_string(),
        expires_at,
        policy_refs: vec![ref_for("offer-policy")],
    }
}

pub(super) fn join(spec: JoinSpec<'_>) -> JoinRequest {
    JoinRequest {
        kind: spec.kind.to_string(),
        target: spec.target.to_string(),
        required_capability: spec.capability.to_string(),
    }
}

pub(super) fn limits(scale: u64) -> ResourceLimits {
    ResourceLimits {
        max_inflight: 32 * scale,
        max_bytes: 4096 * scale,
        max_topics: 3 * scale,
        max_jobs: 2 * scale,
    }
}

pub(super) fn local_handshake() -> PackedValue {
    let offers = [
        ("join:gossip", "topic:updates", "scoped", Some(100)),
        ("join:jobs", "*", "deny", None),
        ("join:docs", "*", "scoped", None),
    ]
    .map(|(capability, scope, attenuation, exp)| {
        offer(
            OfferSpec {
                capability,
                scope,
                attenuation,
            },
            exp,
        )
    });
    assert_eq!(offers.len(), 3);
    let value = handshake_value(&HandshakeValueInput {
        node_id: "local",
        identity_ref: &ref_for("identity-local"),
        endpoint_id: "iroh:local",
        molten_version: "0.1.0",
        features: &features(),
        requested_joins: &[],
        capability_offers: &offers,
        resource_limits: &limits(1),
        policy_refs: &[ref_for("local-policy")],
        receipt_refs: &[ref_for("local-receipt")],
    })
    .expect("local handshake");
    assert!(value.symbol_record_fields("peer-handshake-v1", 9).is_some());
    value
}

pub(super) fn remote_handshake(features: &FeatureVector) -> PackedValue {
    let joins = [
        ("gossip-topic", "topic:updates", "join:gossip"),
        ("job-queue", "jobs:main", "join:jobs"),
        ("docs-namespace", "docs:private", "join:docs"),
    ]
    .map(|(kind, target, capability)| {
        join(JoinSpec {
            kind,
            target,
            capability,
        })
    });
    assert_eq!(joins.len(), 3);
    let value = handshake_value(&HandshakeValueInput {
        node_id: "remote",
        identity_ref: &ref_for("identity-remote"),
        endpoint_id: "iroh:remote",
        molten_version: "0.2.0",
        features,
        requested_joins: &joins,
        capability_offers: &[offer(
            OfferSpec {
                capability: "join:blobs",
                scope: "blobs:public",
                attenuation: "scoped",
            },
            Some(7),
        )],
        resource_limits: &limits(4),
        policy_refs: &[],
        receipt_refs: &[ref_for("remote-receipt")],
    })
    .expect("remote handshake");
    assert!(value.symbol_record_fields("peer-handshake-v1", 9).is_some());
    value
}
