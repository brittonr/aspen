#![forbid(unsafe_code)]

//! Deterministic randomized differential codec properties for `aspen-sdk` against host
//! `molten-preserves-core`.
// r[verify molten.wasm_component.official_aspen_sdk]

extern crate alloc;

use aspen_sdk::wire::PreservesCodec;

/// Deterministic SplitMix64 generator (zero ambient entropy, zero extra dependencies).
struct DetRng {
    state: u64,
}

impl DetRng {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_bool(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }

    fn next_range(&mut self, max_inclusive: usize) -> usize {
        if max_inclusive == 0 {
            return 0;
        }
        let bound_res = u64::try_from(max_inclusive);
        assert!(bound_res.is_ok(), "small range bound fits u64");
        let Ok(bound) = bound_res else {
            return 0;
        };
        let span_opt = bound.checked_add(1);
        assert!(span_opt.is_some(), "range span does not overflow");
        let Some(span) = span_opt else {
            return 0;
        };
        let Some(raw) = self.next_u64().checked_rem(span) else {
            return 0;
        };
        let value_res = usize::try_from(raw);
        assert!(value_res.is_ok(), "bounded remainder fits usize");
        match value_res {
            Ok(value) => value,
            Err(_) => 0,
        }
    }

    fn next_ascii_string(&mut self, max_len: usize) -> String {
        const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789-_:/";
        let len = self.next_range(max_len);
        let mut out = String::with_capacity(len);
        for _ in 0..len {
            let idx = self.next_range(ALPHABET.len().saturating_sub(1));
            out.push(char::from(ALPHABET[idx]));
        }
        out
    }

    fn next_bytes(&mut self, max_len: usize) -> Vec<u8> {
        let len = self.next_range(max_len);
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            let byte = self.next_u64().to_le_bytes()[0];
            out.push(byte);
        }
        out
    }
}

fn gen_leaf(rng: &mut DetRng) -> aspen_sdk::preserves::PackedValue {
    match rng.next_range(7) {
        0 => aspen_sdk::preserves::PackedValue::Boolean(rng.next_bool()),
        1 => aspen_sdk::preserves::PackedValue::from(rng.next_u64()),
        2 => aspen_sdk::preserves::PackedValue::from(i64::from_ne_bytes(rng.next_u64().to_ne_bytes())),
        3 => aspen_sdk::preserves::PackedValue::from((u128::from(rng.next_u64()) << 64) | u128::from(rng.next_u64())),
        4 => {
            let hi = i128::from(i64::from_ne_bytes(rng.next_u64().to_ne_bytes()));
            let lo = i128::from(rng.next_u64());
            aspen_sdk::preserves::PackedValue::from((hi << 64) | lo)
        }
        5 => aspen_sdk::preserves::PackedValue::String(rng.next_ascii_string(24)),
        6 => aspen_sdk::preserves::PackedValue::ByteString(rng.next_bytes(24)),
        _ => aspen_sdk::preserves::PackedValue::Symbol(rng.next_ascii_string(16)),
    }
}

fn combine_pool_items(
    kind: usize,
    label: String,
    mut items: Vec<aspen_sdk::preserves::PackedValue>,
) -> aspen_sdk::preserves::PackedValue {
    match kind {
        0 => aspen_sdk::preserves::build::record(&label, items),
        1 => aspen_sdk::preserves::PackedValue::Sequence(items),
        2 => aspen_sdk::preserves::PackedValue::Set(items.into_iter().collect()),
        _ => {
            let values = items.split_off(items.len() / 2);
            aspen_sdk::preserves::PackedValue::Dictionary(items.into_iter().zip(values).collect())
        }
    }
}

/// Non-recursive bottom-up nested `PackedValue` tree builder.
fn gen_tree(rng: &mut DetRng) -> aspen_sdk::preserves::PackedValue {
    let leaf_count = rng.next_range(8).saturating_add(1);
    debug_assert!(leaf_count > 0);
    let mut pool = Vec::with_capacity(leaf_count);
    for _ in 0..leaf_count {
        pool.push(gen_leaf(rng));
    }
    let combines = rng.next_range(4);
    for _ in 0..combines {
        let take = rng.next_range(4);
        let keep = pool.len().saturating_sub(take);
        let items = pool.split_off(keep);
        let label = rng.next_ascii_string(12);
        let kind = rng.next_range(3);
        pool.push(combine_pool_items(kind, label, items));
    }
    debug_assert!(!pool.is_empty());
    if pool.len() == 1
        && let Some(root) = pool.pop()
    {
        root
    } else {
        aspen_sdk::preserves::PackedValue::Sequence(pool)
    }
}

fn assert_sdk_host_value_parity(value: &aspen_sdk::preserves::PackedValue) {
    let sdk_bytes = aspen_sdk::wire::encode_canonical_bytes(value);
    let host_bytes = molten_preserves_core::writer::encode_canonical(value);
    assert_eq!(sdk_bytes, host_bytes, "SDK bytes must match host molten-preserves-core byte-for-byte");

    let sdk_ref = aspen_sdk::wire::canonical_content_ref(&sdk_bytes);
    let host_ref = molten_preserves_core::identity::ContentRef::of_value(value);
    assert_eq!(sdk_ref, host_ref, "BLAKE3 content ref must match host exactly");

    let sdk_decoded = aspen_sdk::wire::decode_canonical_bytes(&sdk_bytes, &aspen_sdk::wire::DEFAULT_DECODE_LIMITS);
    let host_decoded =
        molten_preserves_core::reader::decode_canonical(&host_bytes, &aspen_sdk::wire::DEFAULT_DECODE_LIMITS);
    assert_eq!(sdk_decoded, Ok(value.clone()));
    assert_eq!(host_decoded, Ok(value.clone()));

    if let Ok(roundtripped) = sdk_decoded {
        assert_eq!(aspen_sdk::wire::encode_canonical_bytes(&roundtripped), sdk_bytes);
    }
    assert_planted_mutations_denied(&sdk_bytes);
}

fn assert_sdk_host_decode_err_matches(malformed: &[u8]) {
    let sdk_res = aspen_sdk::wire::decode_canonical_bytes(malformed, &aspen_sdk::wire::DEFAULT_DECODE_LIMITS);
    let host_res = molten_preserves_core::reader::decode_canonical(malformed, &aspen_sdk::wire::DEFAULT_DECODE_LIMITS);
    assert!(matches!(
        (sdk_res, host_res),
        (Err(aspen_sdk::wire::CodecError::Decode(sdk_err)), Err(host_err)) if sdk_err == host_err
    ));
}

fn assert_planted_mutations_denied(sdk_bytes: &[u8]) {
    let mut with_trailing = sdk_bytes.to_vec();
    with_trailing.push(0x81);
    assert_sdk_host_decode_err_matches(&with_trailing);

    let mut with_annotation = Vec::with_capacity(sdk_bytes.len().saturating_add(2));
    with_annotation.push(0x85);
    with_annotation.push(0x81);
    with_annotation.extend_from_slice(sdk_bytes);
    assert_sdk_host_decode_err_matches(&with_annotation);

    if sdk_bytes.len() > 1 {
        assert_sdk_host_decode_err_matches(&sdk_bytes[..sdk_bytes.len().saturating_sub(1)]);
    }
}

#[test]
fn differential_property_256_nested_preserves_trees_match_host_byte_for_byte() {
    let boundary_values = [
        aspen_sdk::preserves::PackedValue::Boolean(false),
        aspen_sdk::preserves::PackedValue::Boolean(true),
        aspen_sdk::preserves::PackedValue::from(0_u64),
        aspen_sdk::preserves::PackedValue::from(1_u64),
        aspen_sdk::preserves::PackedValue::from(u64::MAX),
        aspen_sdk::preserves::PackedValue::from(-1_i64),
        aspen_sdk::preserves::PackedValue::from(i64::MIN),
        aspen_sdk::preserves::PackedValue::from(i64::MAX),
        aspen_sdk::preserves::PackedValue::from(u128::MAX),
        aspen_sdk::preserves::PackedValue::from(i128::MIN),
        aspen_sdk::preserves::PackedValue::from(i128::MAX),
        aspen_sdk::preserves::PackedValue::String(String::from("utf8-\u{03bb}-\u{2603}-\u{1f980}")),
        aspen_sdk::preserves::PackedValue::ByteString(Vec::new()),
        aspen_sdk::preserves::PackedValue::Symbol(String::new()),
    ];
    for value in &boundary_values {
        assert_sdk_host_value_parity(value);
    }
    let mut rng = DetRng::new(0x00c4_5d6c_c0de_2026);
    for _ in 0..256 {
        let value = gen_tree(&mut rng);
        assert_sdk_host_value_parity(&value);
    }
}

#[test]
fn typed_preserves_codec_roundtrips_and_enforces_payload_and_range_bounds() {
    let mut rng = DetRng::new(0x7a5b_1931_0000_00c4);
    for _ in 0..128 {
        let is_flag = rng.next_bool();
        assert_eq!(bool::from_canonical_bytes(&is_flag.to_canonical_bytes()), Ok(is_flag));

        let raw_bytes = rng.next_u64().to_le_bytes();
        let n_u32 = u32::from_le_bytes([raw_bytes[0], raw_bytes[1], raw_bytes[2], raw_bytes[3]]);
        assert_eq!(u32::from_canonical_bytes(&n_u32.to_canonical_bytes()), Ok(n_u32));

        let n_u64 = rng.next_u64();
        assert_eq!(u64::from_canonical_bytes(&n_u64.to_canonical_bytes()), Ok(n_u64));
        assert_eq!(
            n_u64.content_ref(),
            molten_preserves_core::identity::ContentRef::of_value(&n_u64.encode_preserves())
        );

        let n_i64 = i64::from_ne_bytes(rng.next_u64().to_ne_bytes());
        assert_eq!(i64::from_canonical_bytes(&n_i64.to_canonical_bytes()), Ok(n_i64));

        let text = rng.next_ascii_string(32);
        assert_eq!(String::from_canonical_bytes(&text.to_canonical_bytes()), Ok(text.clone()));

        let raw = rng.next_bytes(32);
        let cref = aspen_sdk::preserves::ContentRef::of_bytes(&raw);
        assert_eq!(Vec::<u8>::from_canonical_bytes(&raw.to_canonical_bytes()), Ok(raw));
        assert_eq!(aspen_sdk::preserves::ContentRef::from_canonical_bytes(&cref.to_canonical_bytes()), Ok(cref));

        let opt_val: Option<u64> = if rng.next_bool() { Some(n_u64) } else { None };
        assert_eq!(Option::<u64>::from_canonical_bytes(&opt_val.to_canonical_bytes()), Ok(opt_val));

        let vec_val = vec![text, rng.next_ascii_string(16)];
        assert_eq!(Vec::<String>::from_canonical_bytes(&vec_val.to_canonical_bytes()), Ok(vec_val));
    }
    assert_typed_codec_negatives();
}

fn assert_typed_codec_negatives() {
    assert_eq!(
        u64::from_canonical_bytes(&(-1_i64).to_canonical_bytes()),
        Err(aspen_sdk::wire::CodecError::IntegerOutOfRange)
    );
    assert_eq!(
        u32::from_canonical_bytes(&(u64::from(u32::MAX).saturating_add(1)).to_canonical_bytes()),
        Err(aspen_sdk::wire::CodecError::IntegerOutOfRange)
    );
    assert_eq!(
        bool::from_canonical_bytes(&String::from("true").to_canonical_bytes()),
        Err(aspen_sdk::wire::CodecError::TypeMismatch { expected: "boolean" })
    );
    assert!(matches!(
        aspen_sdk::preserves::ContentRef::from_canonical_bytes(&String::from("not-a-blake3-ref").to_canonical_bytes()),
        Err(aspen_sdk::wire::CodecError::InvalidRef(_))
    ));
    let tight_limits = aspen_sdk::preserves::DecodeLimits {
        max_bytes: 8,
        max_depth: 4,
        max_nodes: 16,
        max_container_items: 8,
    };
    let oversized = String::from("0123456789abcdef").to_canonical_bytes();
    assert!(matches!(
        String::from_canonical_bytes_with_limits(&oversized, &tight_limits),
        Err(aspen_sdk::wire::CodecError::PayloadTooLarge { max_bytes: 8, .. })
    ));
}
