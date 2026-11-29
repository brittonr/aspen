//! Digests computed by Cairn 0.2.1 itself (`cairn_core::canonical_json` and
//! `cairn_core::canonical_json_hash` at `965591480848b144bd7e4e7288d3c17675f2ea31`), pinned so the
//! mirror cannot drift. The scratch program and its output are recorded in
//! `.cairn/changes/eliminate-self-certifying-evidence-gates/tasks.md`.

/// `(input, Cairn canonical JSON, Cairn canonical_json_hash)`.
const CAIRN_VECTORS: &[(&str, &str, &str)] = &[
    (
        r#"{"b":1,"a":{"d":[3,2,1],"c":null}}"#,
        r#"{"a":{"c":null,"d":[3,2,1]},"b":1}"#,
        "30fd9aae95a1f7275899c7ee032d697c49f6181476d226ea71dec4d54081ed7b",
    ),
    (
        r#"[{"z":1,"y":2},{"b":{"d":4,"c":3}}]"#,
        r#"[{"y":2,"z":1},{"b":{"c":3,"d":4}}]"#,
        "38eae92101962dc81b346779dd9c6452dbf277fe19cac39484b7c7d308cd9585",
    ),
    (
        r#"{"text":"h\u00e9llo \u2713 \u0000 \"quoted\" \\ tab\t newline\n \ud83d\ude00 \u001f","emoji":"😀","slash":"a/b"}"#,
        r#"{"emoji":"😀","slash":"a/b","text":"héllo ✓ \u0000 \"quoted\" \\ tab\t newline\n 😀 \u001f"}"#,
        "dd7c210b7ca67a16d47c2681156fb86c6f9e4bc058dafd082ee4e57ba3f2a73b",
    ),
    (
        r#"{"neg":-42,"big":18446744073709551615,"bigneg":-9223372036854775808,"float":3.14159,"exp":1e300,"small":-0.000001,"whole":2.0,"zero":-0.0}"#,
        r#"{"big":18446744073709551615,"bigneg":-9223372036854775808,"exp":1e+300,"float":3.14159,"neg":-42,"small":-1e-6,"whole":2.0,"zero":-0.0}"#,
        "934e6e8dee055b29575b0866119a6cc2feaf8cc271649bf2929b3f4a2f53175f",
    ),
    ("{}", "{}", "6e46dd10defc9b56c29a6ec56b508c21f54c08192194e4df25bf36f0c9c3c279"),
    ("null", "null", "03f88b99c3d8073bba8948d6e762aac443b265f606cc05abd4d172f03a4def6a"),
    (
        r#"{"Z":1,"a":2,"_":3,"10":4,"9":5,"é":6,"e":7}"#,
        r#"{"10":4,"9":5,"Z":1,"_":3,"a":2,"e":7,"é":6}"#,
        "b6490b8688bdf41074903c2e3741554db025bc526289ab9d2b9c75d653f48f12",
    ),
];

/// `cairn validate --root . --policy policy.json --strict` output from the Cairn 0.2.1 CLI over
/// a freshly initialized root.
const CAIRN_STRICT_RECEIPT: &str = include_str!("strict-receipt.json");

fn parse(input: &str) -> serde_json::Value {
    serde_json::from_str(input).expect("vector input is JSON")
}

#[test]
fn canonical_json_matches_cairn_bytes_for_every_vector() {
    for (input, canonical, _) in CAIRN_VECTORS {
        assert_eq!(super::canonical_json(&parse(input)), *canonical, "canonical JSON of {input}");
    }
}

#[test]
fn canonical_json_hash_matches_cairn_digests_for_every_vector() {
    for (input, _, digest) in CAIRN_VECTORS {
        assert_eq!(super::canonical_json_hash(&parse(input)), *digest, "digest of {input}");
    }
}

#[test]
fn recomputes_the_receipt_hash_of_a_real_cairn_strict_receipt() {
    let mut receipt = parse(CAIRN_STRICT_RECEIPT);
    let object = receipt.as_object_mut().expect("receipt object");
    let declared = object.remove("receipt_hash").expect("receipt_hash field");
    // `cairn validate` attaches the store resolution after hashing.
    object.remove("resolution");
    assert_eq!(declared.as_str(), Some("04d5a883466052fe946472dcf1e6590a91ae0d62c58820ae17c22148e0541249"));
    assert_eq!(Some(super::canonical_json_hash(&receipt).as_str()), declared.as_str());
}

#[test]
fn one_changed_input_byte_changes_the_digest() {
    let (input, _, digest) = CAIRN_VECTORS[0];
    let changed = input.replacen("\"b\":1", "\"b\":2", 1);
    assert_ne!(changed, input);
    assert_ne!(super::canonical_json_hash(&parse(&changed)), digest);
}
