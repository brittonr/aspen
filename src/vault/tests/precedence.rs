//! Values holding several sensitive markers in sets and dictionaries. The redaction reason names
//! the first marker in Preserves value order, as the pre-extraction `IOValue` walk found it, not
//! the first in the canonical byte order a `PackedValue` keeps. Refs captured from commit
//! `493563368` (`src/parity_capture/redaction_order.rs` in the pre-extraction checkout).

use super::*;

/// A source, its marker's commitment and path refs, then, under the default profile and under
/// `parity-redaction-profile`, the marker's receipt ref, the marker (and output) ref, and the
/// transform receipt ref.
struct Ordered {
    source: &'static str,
    commitment: &'static str,
    path: &'static str,
    receipts: [&'static str; 2],
    markers: [&'static str; 2],
    transforms: [&'static str; 2],
}

const SET: Ordered = Ordered {
    source: "#{<credential 1> <private 2>}",
    commitment: "blake3:9fef0927745f7165ceed21b3c1f61df478d4be6edf442a08ea9e4ee065c0acf6",
    path: "blake3:184e896de434f4b21b0216c97eb4434f42c4c8b48975c5c2a334a49bc9c73321",
    receipts: [
        "blake3:8ba2fca3895b5cff993a8c649e3e9711c8c0d0de49a6b18478655e4949d3a9f8",
        "blake3:71be3a808051c7ba6fdb7298dcb329eaf7a2c3ca6696d44e8c2827ed40a92cd5",
    ],
    markers: [
        "blake3:c0bb218881ed30234aa62d031895a2eeadaf22257f3d93f7c089e099e299cde8",
        "blake3:94b6755ec38c8bb8a095cddc045fe0e5e5f30f88ea12b588869607c9a1a74922",
    ],
    transforms: [
        "blake3:a4bf7fe35e6a7a5d7dd58d6984a7445a57878ca6bf454c91a277669520a7a692",
        "blake3:0c20b36249a0ee0f6592ee79870b83bbf7cd7304bb452c56ee3c6948d6c51c2f",
    ],
};

const ORDERED: [Ordered; 5] = [
    SET,
    Ordered {
        source: "#{<private 2> <credential 1>}",
        ..SET
    },
    Ordered {
        source: "{\"api_key\": <credential \"k\">, \"tls\": <private \"p\">}",
        commitment: "blake3:c3a61a8d987891498526d37effcb708e499e414606bfd5d0213cf02c6c54343a",
        path: "blake3:7dc5559e96812716bf01fb079fc91f09fcf3a6403266566357507bd91d2dc3c7",
        receipts: [
            "blake3:90e59deae53299a9f1df4728cf551b1a4f761132d1a791c2819515ba928bd258",
            "blake3:9114da126aaf7593a6f843b8942ba192106bd114a6a5361b7f9ebc4d12b19d0a",
        ],
        markers: [
            "blake3:6051d1c37bcc762a3fd8d7e723962adad8d8a308ce7fe77c47d469de2db4860d",
            "blake3:aaa874f360558f5db0a7e03446cdb4599dbdcce5fa92f0dbc2708582a3dbe504",
        ],
        transforms: [
            "blake3:de400516430582977ea5c9a7c4cae9ebc841d31eb4aa530dc445973bb0b70e3d",
            "blake3:f13a330b7b0a2f3032dde6b5fcce23e1c8ce679d30ebd977236721aeac1946e2",
        ],
    },
    Ordered {
        source: "<wrapper [{\"tls\": <private \"p\">, \"api_key\": <credential \"k\">}]>",
        commitment: "blake3:5eab4122cff35808813fb1d0b4764f9396b01dbd6b89dca96967b0207740fd91",
        path: "blake3:b8ea50a2c25392d33f624bbc400b3caa79274947b2004fd98ff68d071124317d",
        receipts: [
            "blake3:bef16fe10294677df7ab60d59c4924d2d40cecd23498d16176db97e86918157a",
            "blake3:951641f4e44c9a5dc173531d3d05611bc8bee37368729135f3209d700cd45dc3",
        ],
        markers: [
            "blake3:3f3719faa77ca49c79a7cde6f13cbd65e76e9e0f537bfea69772f7c9505873c1",
            "blake3:ab33088fa0f583d1b2ddb1be02c1bbcda285c0264330736ddeb09fc3d803819b",
        ],
        transforms: [
            "blake3:554edcbe6fde7e8bf5cf835aba20659a1ec5088567a1d4fb7d3ad39aad70bc95",
            "blake3:dfbf4979d714833e7bf343d222e65bc5946f953ec88266e70c74eef2b0549a0d",
        ],
    },
    Ordered {
        source: "#{#{<private 1>} #{<credential 1>} {\"k\": <encrypted-ref 1>}}",
        commitment: "blake3:1198a2aaa83b5d5da0ced75195a122c8dedf3d3fdcc2dfbacd1dc1065f1f0008",
        path: "blake3:98af8f2cdf45df55bf352887a7eeab3403c1121efb306e0f2fc113dea36c877e",
        receipts: [
            "blake3:ec1676855b18e12385225395a9c2587c182486992a18148f463c760c5b7a6ece",
            "blake3:cb018c32cb59cb6b9a759bdfe1549646c9e14fc3d805ec6abea133ca87ceecf2",
        ],
        markers: [
            "blake3:b8452dae92a3081b6752f67d3ebed46e30966baa5d569edf2fce1989a1c8a159",
            "blake3:f4b87cce62bb40569304e05ebaa8b428994da4aad73de912cad03a78aff43005",
        ],
        transforms: [
            "blake3:a1b489bbcc354ea9bafa401b3bc8248fd2eb98412e47f126edc87f10b8a7e608",
            "blake3:7b6ebf9d0d0ded3f836eabe44da2eeefb73b5ed70d16a5adec36416b53f1ef35",
        ],
    },
];

#[test]
fn multi_marker_redaction_matches_the_pre_extraction_value_order() {
    let profile = fixture_ref("parity-redaction-profile");
    for case in &ORDERED {
        let value = text(case.source);
        for (index, profile_ref) in [None, Some(profile.as_str())].into_iter().enumerate() {
            let view = redacted_view(&value, profile_ref).expect("redaction");
            let expected = text(&marker_text(MarkerParts {
                reason: "credential",
                commitment: case.commitment,
                path: case.path,
                receipt: case.receipts[index],
            }));
            let bytes = molten_preserves_core::writer::encode_canonical(&view.value);
            assert_eq!(bytes, crate::codec::canonical_bytes(&expected).expect("bytes"), "{}", case.source);
            let (marker, transform) = (view.marker.expect("marker"), view.transform_receipt.expect("transform"));
            assert_eq!(
                (marker.reason.as_str(), marker.marker_ref.as_str(), transform.output_ref.as_str()),
                ("credential", case.markers[index], case.markers[index]),
                "{}",
                case.source
            );
            assert_eq!(transform.receipt_ref, case.transforms[index], "{}", case.source);
            assert_eq!(redacted_value(&value, profile_ref).expect("value"), shell(&view.value));
        }
    }
}

/// Every pinned case discriminates: walking the packed form in byte order meets `private` first.
#[test]
fn byte_order_would_name_another_marker_for_every_pinned_case() {
    for case in &ORDERED {
        let packed = crate::codec::packed_from_iovalue(&text(case.source)).expect("packed");
        let found = molten_preserves_core::inspect::catalog::find_sensitive(&packed).expect("walk").expect("marker");
        assert_eq!(found.token, "private", "{}", case.source);
    }
}
