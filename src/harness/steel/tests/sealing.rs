use super::*;

struct SampleFixture {
    name: &'static str,
    schema_id: &'static str,
    domain_tag: &'static str,
    kamacite_preserves_text: &'static str,
    rust_payload: fn() -> molten_preserves_core::model::PackedValue,
}

fn world_receipt_payload() -> molten_preserves_core::model::PackedValue {
    let mut dict = molten_preserves_core::model::collections::PackedDictionary::new();
    dict.insert(
        molten_preserves_core::model::PackedValue::symbol("zeta"),
        molten_preserves_core::model::PackedValue::from(2_u64),
    );
    dict.insert(
        molten_preserves_core::model::PackedValue::symbol("alpha"),
        molten_preserves_core::model::PackedValue::string("canonical"),
    );
    molten_preserves_core::model::PackedValue::symbol_record("world-receipt", vec![
        molten_preserves_core::model::PackedValue::string("aspen.world.receipt.v2"),
        molten_preserves_core::model::PackedValue::Dictionary(dict),
        molten_preserves_core::model::PackedValue::Boolean(true),
    ])
}

fn rising_tide_fixture_payload() -> molten_preserves_core::model::PackedValue {
    let mut meta = molten_preserves_core::model::collections::PackedDictionary::new();
    meta.insert(
        molten_preserves_core::model::PackedValue::symbol("repo"),
        molten_preserves_core::model::PackedValue::string("Aspen"),
    );
    let prev_host = meta.insert(
        molten_preserves_core::model::PackedValue::symbol("host"),
        molten_preserves_core::model::PackedValue::string("aspen1"),
    );
    let prev_arch = meta.insert(
        molten_preserves_core::model::PackedValue::symbol("arch"),
        molten_preserves_core::model::PackedValue::string("x86_64-linux"),
    );
    debug_assert!(prev_host.is_none());
    debug_assert!(prev_arch.is_none());
    molten_preserves_core::model::PackedValue::symbol_record("kamacite-rising-tide-fixture", vec![
        molten_preserves_core::model::PackedValue::Dictionary(meta),
        molten_preserves_core::model::PackedValue::from(1_700_000_000_u64),
        molten_preserves_core::model::PackedValue::Sequence(vec![molten_preserves_core::model::PackedValue::string(
            "no-ambient-clock",
        )]),
    ])
}

fn mantle_lease_fixture_payload() -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::model::PackedValue::symbol_record("kamacite-mantle-lease-fixture", vec![
        molten_preserves_core::model::PackedValue::string("lease-golden-1"),
        molten_preserves_core::model::PackedValue::string("britton-desktop"),
        molten_preserves_core::model::PackedValue::Sequence(vec![
            molten_preserves_core::model::PackedValue::string("/nix/store/aaa-toolchain"),
            molten_preserves_core::model::PackedValue::string("/nix/store/bbb-world"),
        ]),
        molten_preserves_core::model::PackedValue::from(1_000_u64),
        molten_preserves_core::model::PackedValue::from(6_000_u64),
    ])
}

fn sample_corpus() -> [SampleFixture; 3] {
    [
        SampleFixture {
            name: "world-receipt-unsorted-dict",
            schema_id: "aspen.world.receipt.v2",
            domain_tag: "aspen.world-receipt.envelope.v2",
            kamacite_preserves_text: r#"<world-receipt "aspen.world.receipt.v2" {zeta: 2, alpha: "canonical"} #t>"#,
            rust_payload: world_receipt_payload,
        },
        SampleFixture {
            name: "rising-tide-fixture",
            schema_id: "aspen.rising-tide.receipt.v1",
            domain_tag: "aspen.rising-tide.envelope.v2",
            kamacite_preserves_text: r#"<kamacite-rising-tide-fixture {repo: "Aspen", host: "aspen1", arch: "x86_64-linux"} 1700000000 ["no-ambient-clock"]>"#,
            rust_payload: rising_tide_fixture_payload,
        },
        SampleFixture {
            name: "mantle-lease-fixture",
            schema_id: "aspen.mantle.gc-lease.v1",
            domain_tag: "aspen.mantle-coord.envelope.v2",
            kamacite_preserves_text: r#"<kamacite-mantle-lease-fixture "lease-golden-1" "britton-desktop" ["/nix/store/aaa-toolchain" "/nix/store/bbb-world"] 1000 6000>"#,
            rust_payload: mantle_lease_fixture_payload,
        },
    ]
}

fn assert_fixture_parity(fixture: &SampleFixture) {
    let rust_env = molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
        molten_preserves_core::kamacite_v2::EnvelopeScope {
            schema_id: fixture.schema_id,
            domain_tag: fixture.domain_tag,
        },
        (fixture.rust_payload)(),
    )
    .expect("rust core seal");
    let expected_wire_hex: String = rust_env.canonical_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let expected_env_digest = rust_env.envelope_digest().as_hex();
    let expected_payload_digest = rust_env.payload_digest().as_hex();

    let shell_env = molten_engine_shell::SteelOrchestrationRecord::seal_kamacite_v2_preserves_text(
        molten_preserves_shell::kamacite_v2::EnvelopeScope {
            schema_id: fixture.schema_id,
            domain_tag: fixture.domain_tag,
        },
        fixture.kamacite_preserves_text,
    )
    .expect("engine-shell seal");
    assert_eq!(shell_env.canonical_bytes, rust_env.canonical_bytes(), "{}: engine-shell bytes", fixture.name);
    assert_eq!(shell_env.envelope_digest.as_hex(), expected_env_digest, "{}: engine-shell env digest", fixture.name);
    assert_eq!(
        shell_env.payload_digest.as_hex(),
        expected_payload_digest,
        "{}: engine-shell payload digest",
        fixture.name
    );

    assert_steel_vm_matches(fixture, ExpectedDigests {
        wire_hex: &expected_wire_hex,
        env_digest: expected_env_digest,
        payload_digest: expected_payload_digest,
    });
    assert_planted_negatives(fixture, &expected_wire_hex);
}

struct ExpectedDigests<'a> {
    wire_hex: &'a str,
    env_digest: &'a str,
    payload_digest: &'a str,
}

fn assert_steel_vm_matches(fixture: &SampleFixture, expected: ExpectedDigests<'_>) {
    let steel_source = format!(
        r#"
            (define (main input)
              (if (kamacite-verify-v2-schema
                    (kamacite-seal-v2-hex "{schema}" "{domain}" "{text}")
                    "{schema}"
                    "{domain}")
                  (string-append
                    (kamacite-seal-v2-hex "{schema}" "{domain}" "{text}")
                    (string-append "|"
                      (string-append
                        (kamacite-envelope-digest-v2 (kamacite-seal-v2-hex "{schema}" "{domain}" "{text}"))
                        (string-append "|"
                          (kamacite-payload-digest-v2 (kamacite-seal-v2-hex "{schema}" "{domain}" "{text}"))))))
                  "deny"))
            "#,
        schema = escape_steel_string(fixture.schema_id),
        domain = escape_steel_string(fixture.domain_tag),
        text = escape_steel_string(fixture.kamacite_preserves_text),
    );
    let first = run(&steel_source);
    let second = run(&steel_source);
    assert_eq!(first.meter, second.meter, "{}: deterministic metering", fixture.name);
    let raw_output = first.outcome.expect("steel kamacite script succeeds");
    let parts: Vec<&str> = raw_output.trim_matches('"').split('|').collect();
    assert_eq!(parts.len(), 3, "{}: expected wire|env_digest|payload_digest, got {raw_output}", fixture.name);
    assert_eq!(
        parts[0], expected.wire_hex,
        "{}: Steel vs Rust packed Preserves bytes must be bit-identical",
        fixture.name
    );
    assert_eq!(parts[1], expected.env_digest, "{}: Steel vs Rust envelope BLAKE3 digest must match", fixture.name);
    assert_eq!(
        parts[2], expected.payload_digest,
        "{}: Steel vs Rust payload BLAKE3 digest must match",
        fixture.name
    );
    assert_eq!(parts[1].len(), 64);
    assert!(parts[1].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
}

fn assert_planted_negatives(fixture: &SampleFixture, expected_wire_hex: &str) {
    let trailing_script = format!(r#"(define (main input) (kamacite-envelope-digest-v2 "{expected_wire_hex}00"))"#);
    assert!(run(&trailing_script).outcome.is_err(), "{}: trailing byte must fail closed in Steel", fixture.name);

    let upper_script = format!(
        r#"(define (main input) (kamacite-envelope-digest-v2 "{}"))"#,
        expected_wire_hex.to_ascii_uppercase()
    );
    assert!(run(&upper_script).outcome.is_err(), "{}: uppercase hex must fail closed in Steel", fixture.name);

    let wrong_schema_script = format!(
        r#"(define (main input) (if (kamacite-verify-v2-schema "{expected_wire_hex}" "aspen.wrong.schema" "{}") "ok" "no"))"#,
        escape_steel_string(fixture.domain_tag)
    );
    assert!(
        run(&wrong_schema_script).outcome.is_err(),
        "{}: wrong schema must fail closed in Steel",
        fixture.name
    );
}

// r[verify molten.preserves.steel_rust_nickel_blake3_parity]
#[test]
fn steel_rust_and_kamacite_nickel_golden_corpus_produce_bit_identical_preserves_and_blake3_digests() {
    for fixture in sample_corpus() {
        assert_fixture_parity(&fixture);
    }
}
