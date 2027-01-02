//! Redaction output parity: for each input the pre-extraction root crate redacted (or passed
//! through), the kernel produces the same output bytes (pinned as their `blake3:` identity, the
//! marker ref), marker reason, and transform receipt identity, with and without a profile ref.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A redacted input: its marker reason, then output and transform refs under the default
/// profile and under `r("parity-redaction-profile")`.
struct Redacted {
    name: &'static str,
    reason: &'static str,
    default_refs: (&'static str, &'static str),
    profile_refs: (&'static str, &'static str),
}

const REDACTED: &[Redacted] = &[
    Redacted {
        name: "credential",
        reason: "credential",
        default_refs: (
            "blake3:f5944aea84543283de5cd9725a956b65804b16a892c7127b547aeb08e70ac1ae",
            "blake3:28bb68518c8e0b3eb01b87112980d1250aefabc858ee42df6fcb1d122e08ff84",
        ),
        profile_refs: (
            "blake3:f06f6312847bc307850a7390ae552eea8443e97fe443e37eccc69433454a4b13",
            "blake3:c1ad931da7a45d14c7aaec2f4553cae69e236e8395b039502de949ac0c8d21bf",
        ),
    },
    Redacted {
        name: "nested-secret",
        reason: "secret",
        default_refs: (
            "blake3:da114e35217c5b6afa1e884616aae9d415c36197f95c776740ce64679082f273",
            "blake3:8072bac36f24680443315e577fadb1a7314e2c2dc2519e24091bffa148fbcc41",
        ),
        profile_refs: (
            "blake3:cef7b8f4ed9713a1972b2525d7dd8080803a9334d19a852da266c473b5cc9a60",
            "blake3:f0249ca348de6201c2bb30e7c3b22dc7621b771d80270671464fa274f2c0651e",
        ),
    },
    Redacted {
        name: "string-marker",
        reason: "secret",
        default_refs: (
            "blake3:3bf39ec6840a1fbddfcd08e8ab8ddb2be4aa713e910401f4566ab0e14d452a3e",
            "blake3:92f2202231159926950ed99bc60e5563904fbe5890202c58704edfd9371f9edf",
        ),
        profile_refs: (
            "blake3:28aa1b072cfa64ce3fe627d54d1710f1bf813306b73606e8fbdea57ab77478ee",
            "blake3:99b0c4bf288db2744e1bd98b77627bb952c49126f4ba69b6b523375d309796e2",
        ),
    },
    Redacted {
        name: "prefix-label",
        reason: "secret",
        default_refs: (
            "blake3:6e8f401f0308936f21f79ae49e0a3f678bd56066180202cfdb90ca7a8663f050",
            "blake3:a64351e2822f1432189726ded35c95cb7e2fc60de7271c0fe34ec2068ca1d0cd",
        ),
        profile_refs: (
            "blake3:c1e19ff7e01b30fbac0e7e6f4f1c7aba3a591e04449e092636f607772e4de491",
            "blake3:be31f60bef56e8e070858fe70b7c50b974b1d9b99eacbe56f604803e67fc4f3f",
        ),
    },
    Redacted {
        name: "quoted-symbol",
        reason: "secret",
        default_refs: (
            "blake3:855cca4ec08ef57bf3a22ec0c8cdc394818903a78d23f8656c369b441ee7956f",
            "blake3:9ac52effde4f327ed325cdeeaab1db7c2619209748638e9ecc332200760faeb2",
        ),
        profile_refs: (
            "blake3:ce48381b6d7cd4d511656b887902a911517dac671fbed7124397d9eb90b8339f",
            "blake3:84c6aeafc22d95203b503a9ef5575b775799e57297568f50abdbe7bfd9cefb2d",
        ),
    },
    Redacted {
        name: "dictionary",
        reason: "encrypted-ref",
        default_refs: (
            "blake3:4141c818d758557b29299f7efd6ffd796421a81b772afd0a48fbc35602d7b3f4",
            "blake3:238682d95025efc4e06bf8ec6e35bc9ec28e75181930bcd86ef877b705c63a1d",
        ),
        profile_refs: (
            "blake3:c965b396aae5a6d2a7cb348a894f52417da7b1d8911f60c1cd21cf291f837a89",
            "blake3:68457f2ad1511c85da84b6e16360dbaa18f6479c0cc26def7f6e400b009c64dc",
        ),
    },
    Redacted {
        name: "set",
        reason: "private",
        default_refs: (
            "blake3:92a0804f117449e4770a917518ad134a760db9a763c692e4d6054333433c0bb0",
            "blake3:0ffe1bc17d31aca0d8b3328cf3f3664658efc959fbc5f348e7085d70c6e696e5",
        ),
        profile_refs: (
            "blake3:5c14d2e1255bd19131d6c65826bd7ca8065ee3d3c58f21814d5a2cb53307a2f2",
            "blake3:0e8804e99ef183150f66c7d64cc954492e1aa128363e8ea27ba1dcf678c00bda",
        ),
    },
    Redacted {
        name: "confidential",
        reason: "secret",
        default_refs: (
            "blake3:6ea1fd2fb329b0cd16cf8d9873337fe6c28198d273b5af17058e4911b43c7861",
            "blake3:158d50f61634cccc5f600daf30e5250049503f8a4290b17522f2eeaa48d07c27",
        ),
        profile_refs: (
            "blake3:4c1d09f05c3019987b7bb4502936eb4e43d148f2a19a2ad9fc3a4e9469651720",
            "blake3:7171d5a415bf306095e394939e66a240af893926ed63d09dd0b043aada2a24f3",
        ),
    },
    Redacted {
        name: "embedded",
        reason: "credential",
        default_refs: (
            "blake3:a96256b43b9686d84d31edd20e746824df19d4821a677d5319e2d19a9d0a5792",
            "blake3:e0e3a89d80e060cc88d7128210c67772f3ffd49bfd1cbdc9a926d9a966dee1b9",
        ),
        profile_refs: (
            "blake3:6e33754678b89b1d4a194f3c247bd10c3b6ce56d178fd22dfa58bfa22cfb4a33",
            "blake3:4b3281dbc09c5b43719251974b7ebd7e1dac9b2d1fc25b3acbc712d4f60e7448",
        ),
    },
    Redacted {
        name: "secret-ref-v1",
        reason: "secret",
        default_refs: (
            "blake3:8e11f9b0249b00b94a697ac9e376734a074d5b746f4263b109aeb5783de13e43",
            "blake3:1eda24d091048b01e5f9c2e53c7cade022ed680fad109af5d69c466fe3cdfd34",
        ),
        profile_refs: (
            "blake3:02482e36e603da602ff606075d38b2d267e4fc83fc35f36fa8ed3f41f446b7ad",
            "blake3:e74e267f876b9bc7424965e25e2ff5e43b5c7a06f966debe5fc5daa9cc41a7ba",
        ),
    },
];

/// Inputs the root crate passed through unchanged, with their canonical bytes.
const PASSED: &[(&str, &str)] = &[
    ("plain", "b4b303646f63b105706c61696e84"),
    ("quoted-label", "b4b3087365637265742078b0010184"),
    ("bare-symbol", "b4b30777726170706572b30673656372657484"),
    ("bytes", "b4b30777726170706572b2073c73656372657484"),
    ("annotated", "b4b30178b0010184"),
];

/// The capture's inputs, built structurally (the capture parsed their text form).
fn input(name: &str) -> PackedValue {
    assert!(!name.is_empty());
    let one = || u64_value(1);
    let value = match name {
        "credential" => record("credential", vec![string("do-not-render")]),
        "nested-secret" => record("wrapper", vec![record("secret", vec![string("x")])]),
        "string-marker" => record("wrapper", vec![string("<credential \"diagnostic-looking\">")]),
        "plain" => record("doc", vec![string("plain")]),
        "prefix-label" => record("secretive", vec![one()]),
        "quoted-label" => record("secret x", vec![one()]),
        "quoted-symbol" => record("wrapper", vec![symbol("a<secret")]),
        "bare-symbol" => record("wrapper", vec![symbol("secret")]),
        "bytes" => record("wrapper", vec![PackedValue::ByteString(b"<secret".to_vec())]),
        "dictionary" => {
            PackedValue::Dictionary([(string("k"), record("encrypted-ref", vec![string("x")]))].into_iter().collect())
        }
        "set" => PackedValue::Set([record("private", vec![one()])].into_iter().collect()),
        "confidential" => record("x", vec![record("confidential-label-v1", Vec::new())]),
        "embedded" => record("x", vec![PackedValue::embedded(record("credential", vec![string("y")]))]),
        "annotated" => record("x", vec![one()]),
        _ => sequence(vec![one(), record("secret-ref-v1", vec![string("z")])]),
    };
    assert!(!molten_preserves_core::build::canonical_hash(&value).is_empty());
    value
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn redaction_output_matches_the_pre_extraction_bytes() {
    let profile = r("parity-redaction-profile");
    for case in REDACTED {
        let value = input(case.name);
        assert!(contains_secret_marker(&value).expect("scan"), "{} carries a marker", case.name);
        for (profile_ref, (output_ref, transform_ref)) in
            [(None, case.default_refs), (Some(profile.as_str()), case.profile_refs)]
        {
            let view = redacted_view(&value, profile_ref, sole_marker(&value)).expect("redaction");
            let marker = view.marker.expect("marker");
            let transform = view.transform_receipt.expect("transform");
            assert_eq!(
                (hash(&view.value), marker.reason.as_str()),
                (output_ref.to_string(), case.reason),
                "{}",
                case.name
            );
            assert_eq!(transform.receipt_ref, transform_ref, "{}", case.name);
            assert_eq!((transform.output_ref.as_str(), transform.source_ref), (output_ref, hash(&value)));
            assert_eq!(redacted_value(&value, profile_ref, sole_marker(&value)).expect("value"), view.value);
        }
    }
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn values_without_text_markers_pass_through_unchanged() {
    for (name, bytes) in PASSED {
        let value = input(name);
        assert_eq!(hex(&molten_preserves_core::writer::encode_canonical(&value)), *bytes, "{name}");
        assert!(!contains_secret_marker(&value).expect("scan"), "{name} carries no marker");
        let view = redacted_view(&value, Some(&r("parity-redaction-profile")), unconsulted).expect("redaction");
        assert_eq!((view.value, view.marker, view.transform_receipt), (value, None, None));
    }
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn redaction_reason_uses_structural_markers_not_rendered_strings() {
    let structural = record("wrapper", vec![record("credential", vec![string("token")])]);
    let structural_marker = redacted_view(&structural, None, sole_marker(&structural))
        .expect("structural")
        .marker
        .expect("marker");
    assert_eq!(structural_marker.reason, "credential");
    let inert = record("wrapper", vec![string("<credential \"diagnostic-looking\">")]);
    let inert_marker = redacted_view(&inert, None, sole_marker(&inert)).expect("inert").marker.expect("marker");
    assert_eq!(inert_marker.reason, "secret");
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn a_malformed_profile_ref_is_denied_only_when_redaction_applies() {
    let error = redacted_value(&input("credential"), Some("bad-profile"), unconsulted).expect_err("bad profile");
    let expected = "redaction profile ref must be a canonical content ref: invalid harness artifact: \
                    content ref must start with blake3:, got bad-profile";
    assert_eq!(error.to_string(), expected);
    let passed = redacted_value(&input("plain"), Some("bad-profile"), unconsulted).expect("pass-through");
    assert_eq!(passed, input("plain"));
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[hegel::test(test_cases = 16)]
fn redaction_is_stable_and_omits_plaintext(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(1_000_000));
    let plaintext = format!("payload-{salt}");
    let payload = record("secret", vec![string(&plaintext)]);
    let first = redacted_view(&payload, None, sole_marker(&payload)).expect("first redaction");
    let second = redacted_view(&payload, None, sole_marker(&payload)).expect("second redaction");
    assert_eq!(first, second);
    let walk = molten_preserves_core::inspect::find_match(
        &first.value,
        molten_preserves_core::inspect::TokenScope::ALL,
        molten_preserves_core::inspect::TraversalLimits::DEFAULT,
        |_, token| token == plaintext,
    );
    assert_eq!(walk.expect("walk"), None);
}
