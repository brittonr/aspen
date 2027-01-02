//! Bootstrap denial messages and classes, rendered as the shell rendered its `Failure`.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::fault::*;
use molten_preserves_core::model::*;

use super::accord::*;
use crate::failure::*;
use crate::peering::tests::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const PREFIX: &str = "invalid harness artifact: ";

fn assert_denial<T: core::fmt::Debug>(result: Result<T>, expected: &str) {
    let error = result.expect_err(expected);
    assert_eq!(
        (error.failure_kind(), error.failure_text()),
        (FailureKind::InvalidHarness, format!("{PREFIX}{expected}"))
    );
}

fn input() -> BootstrapInput {
    BootstrapInput {
        kind: "seed".to_string(),
        peer: "peer:alpha".to_string(),
        endpoint_id: "iroh:alpha".to_string(),
        provenance_ref: ref_for("provenance"),
        policy_refs: Vec::new(),
    }
}

fn handshake(features: &FeatureVector, joins: &[JoinRequest], offers: &[CapabilityOffer]) -> Result<PackedValue> {
    handshake_value(&HandshakeValueInput {
        node_id: "n",
        identity_ref: &ref_for("i"),
        endpoint_id: "iroh:n",
        molten_version: "0",
        features,
        requested_joins: joins,
        capability_offers: offers,
        resource_limits: &limits(1),
        policy_refs: &[],
        receipt_refs: &[],
    })
}

#[test]
fn bootstrap_input_denials_match_the_shell() {
    assert_denial(
        bootstrap_input_value(&BootstrapInput {
            kind: " ".to_string(),
            ..input()
        }),
        "bootstrap input kind must not be empty",
    );
    assert_denial(
        bootstrap_input_value(&BootstrapInput {
            endpoint_id: "tcp:alpha".to_string(),
            ..input()
        }),
        "expected iroh endpoint id for peer bootstrap, got tcp:alpha",
    );
    assert_denial(
        bootstrap_input_value(&BootstrapInput {
            provenance_ref: "blake3:XYZ".to_string(),
            ..input()
        }),
        "expected canonical content ref for bootstrap input provenance ref, got blake3:XYZ: invalid harness artifact: \
         content ref must be blake3:<64 lowercase hex chars>, got blake3:XYZ",
    );
    assert_denial(
        bootstrap_input_value(&BootstrapInput {
            provenance_ref: "sha256:abc".to_string(),
            ..input()
        }),
        "expected canonical content ref for bootstrap input provenance ref, got sha256:abc: invalid harness artifact: \
         content ref must start with blake3:, got sha256:abc",
    );
}

#[test]
fn handshake_value_denials_match_the_shell() {
    let mut empty = features();
    empty.transports.clear();
    assert_denial(handshake(&empty, &[], &[]), "peer feature vectors must include required feature sets");
    assert_denial(
        handshake(
            &features(),
            &[join(JoinSpec {
                kind: "k",
                target: "",
                capability: "c",
            })],
            &[],
        ),
        "join target must not be empty",
    );
    let offer = CapabilityOffer {
        policy_refs: vec!["nope".to_string()],
        ..offer(
            OfferSpec {
                capability: "c",
                scope: "s",
                attenuation: "a",
            },
            None,
        )
    };
    assert_denial(
        handshake(&features(), &[], &[offer]),
        "expected canonical content ref for capability offer policy ref, got nope: invalid harness artifact: content \
         ref must start with blake3:, got nope",
    );
    let lonely = remote_handshake(&FeatureVector {
        transports: vec!["quic".to_string()],
        ..remote_features()
    });
    assert_denial(
        negotiate_peers(&local_handshake(), &lonely, &NegotiationPolicy::default()),
        "peer negotiation requires at least one common transport",
    );
}

#[test]
fn handshake_shape_denials_match_the_shell() {
    let local = local_handshake();
    assert_denial(parse_handshake(&record("peer-handshake-v0", Vec::new())), "expected <peer-handshake-v1 ...>");
    let schema = replace_first(&local, &string("molten.peer.handshake.v1"), &string("molten.peer.handshake.v0"));
    assert_denial(
        parse_handshake(&schema),
        "expected peer handshake schema molten.peer.handshake.v1, got molten.peer.handshake.v0",
    );
    let check = |status: &str| record("check", vec![string("capability-offers-not-grants"), string(status)]);
    assert_denial(
        parse_handshake(&replace_first(&local, &check("pass"), &check("fail"))),
        "peer bootstrap evidence missing passing capability-offers-not-grants check",
    );
    let node = fields_of(&local)[1].clone();
    let nodes = record("nodes", fields_of(&node).to_vec());
    assert_denial(parse_handshake(&replace_first(&local, &node, &nodes)), "peer handshake missing node field");
    let version = |value: PackedValue| record("version", vec![value]);
    assert_denial(
        parse_handshake(&replace_first(&local, &version(string("0.1.0")), &version(u64_value(1)))),
        "expected string for version",
    );
    let runtime = fields_of(&fields_of(&local)[2])[0].clone();
    let PackedValue::Sequence(items) = &fields_of(&runtime)[0] else {
        panic!("expected runtime sequence, got {runtime:?}");
    };
    let mut set = collections::PackedSet::new();
    for item in items {
        set.insert(item.clone());
    }
    let runtime_set = record("runtime", vec![PackedValue::Set(set)]);
    assert_denial(parse_handshake(&replace_first(&local, &runtime, &runtime_set)), "expected sequence for runtime");
}

#[test]
fn handshake_offer_and_join_denials_match_the_shell() {
    let local = local_handshake();
    let some = |label: &str| record(label, vec![u64_value(100)]);
    assert_denial(
        parse_handshake(&replace_first(&local, &some("some"), &some("maybe"))),
        "expected optional u64 for expires-at",
    );
    let first_offer = match &fields_of(&fields_of(&local)[4])[0] {
        PackedValue::Sequence(offers) => offers[0].clone(),
        other => panic!("expected offers, got {other:?}"),
    };
    let renamed = record("capability-offers", fields_of(&first_offer).to_vec());
    assert_denial(parse_handshake(&replace_first(&local, &first_offer, &renamed)), "expected capability offer");
    let policy = ref_for("offer-policy");
    let blake2 = policy.replacen("blake3:", "blake2:", 1);
    assert_denial(
        parse_handshake(&replace_first(&local, &string(&policy), &string(&blake2))),
        &format!(
            "expected canonical content ref for policy, got {blake2}: invalid harness artifact: content ref must start \
             with blake3:, got {blake2}"
        ),
    );
    let remote = remote_handshake(&remote_features());
    let target = |value: &str| record("target", vec![string(value)]);
    assert_denial(
        parse_handshake(&replace_first(&remote, &target("jobs:main"), &target(""))),
        "join target must not be empty",
    );
}

#[test]
fn handshake_integer_denials_match_the_shell() {
    let local = local_handshake();
    let jobs = |value: PackedValue| record("max-jobs", vec![value]);
    let cases = [
        (PackedValue::from(-1_i128), "u64 out of range for max-jobs: The value -1 is out of range"),
        (
            PackedValue::from(1_u128 << 64),
            "u64 out of range for max-jobs: The value 18446744073709551616 is out of range",
        ),
        (
            PackedValue::SignedInteger(two_pow_128()),
            "u64 out of range for max-jobs: The value 340282366920938463463374607431768211456 is out of range",
        ),
        (string("2"), "expected u64 for max-jobs"),
    ];
    for (value, expected) in cases {
        assert_denial(parse_handshake(&replace_first(&local, &jobs(u64_value(2)), &jobs(value))), expected);
    }
}

/// `2^128`: one more than `u128::MAX`, minimally encoded as `0x01` and sixteen zero bytes.
fn two_pow_128() -> signed::PackedInteger {
    let mut bytes = [0_u8; 17];
    bytes[0] = 1;
    signed::PackedInteger::from_be_bytes(&bytes).expect("2^128")
}
