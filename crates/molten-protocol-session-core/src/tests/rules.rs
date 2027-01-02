//! Admission rules keep the diagnostics the shell reported before the kernel existed.
//!
//! Integer fields keep the shell's `u64` diagnostics: the expected messages are the ones the
//! pre-extraction `IOValue` parser produced at `054b09732` for an endpoint whose `role-id` held
//! each value, read with the same `parse_role_projection` path.

use super::support::*;
use crate::conversation::wire::*;
use crate::manifest::*;
use crate::rules::*;

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn names_admit_the_identifier_alphabet_only() {
    let name_label = molten_preserves_core::view::FieldLabel("protocol name");
    let gate_label = molten_preserves_core::view::FieldLabel("gate");
    assert!(validate_name("proto:request-response_v1.2", name_label).is_ok());
    let error = validate_name("bad name", name_label).expect_err("space");
    assert_eq!(error.to_string(), "invalid protocol name: bad name");
    assert!(validate_name("", name_label).is_err());
    assert!(validate_exchange_id("proto:x").is_ok());
    assert!(validate_exchange_id("x").is_err());
    assert!(validate_conversation_id("session:x").is_ok());
    let error = validate_conversation_id("x").expect_err("prefix");
    assert_eq!(error.to_string(), "expected session: protocol session id, got x");
    assert!(validate_direction("recv").is_ok());
    assert!(validate_direction("offer").is_err());
    assert!(validate_gate_decision("deny", gate_label).is_ok());
    let error = validate_gate_decision("maybe", gate_label).expect_err("decision");
    assert_eq!(error.to_string(), "unsupported gate maybe");
}

// r[verify molten.runtime_spine.canonical_content_refs.migration]
#[test]
fn content_refs_render_the_shell_reference_diagnostic() {
    let payload = molten_preserves_core::view::FieldLabel("payload");
    assert!(require_ref(&content_ref('0'), payload).is_ok());
    let missing = require_ref("sha256:00", payload).expect_err("prefix");
    assert_eq!(
        missing.to_string(),
        "expected canonical content ref for payload, got sha256:00: invalid harness artifact: content ref must start \
         with blake3:, got sha256:00"
    );
    assert_eq!(missing.rendered(), format!("invalid harness artifact: {missing}"));
    let short = require_ref("blake3:00", payload).expect_err("length");
    assert_eq!(
        short.to_string(),
        "expected canonical content ref for payload, got blake3:00: invalid harness artifact: content ref must be \
         blake3:<64 lowercase hex chars>, got blake3:00"
    );
    let upper = content_ref('A');
    let error = require_ref(&upper, payload).expect_err("case");
    assert!(error.to_string().ends_with(&format!("content ref must use lowercase hex chars, got {upper}")));
}

#[test]
fn counts_and_duplicates_are_bounded() {
    assert!(
        ensure_count_at_most(
            CountBound {
                actual: MAX_PROTOCOL_ITEMS,
                maximum: MAX_PROTOCOL_ITEMS
            },
            "roles"
        )
        .is_ok()
    );
    let error = ensure_count_at_most(
        CountBound {
            actual: MAX_PROTOCOL_ITEMS + 1,
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "roles",
    )
    .expect_err("bound");
    assert_eq!(error.to_string(), "roles count 1025 exceeds bound 1024");
    assert!(validate_unique_names(&names(&["client", "server"]), "protocol roles").is_ok());
    let error = validate_unique_names(&names(&["client", "client"]), "protocol roles").expect_err("duplicate");
    assert_eq!(error.to_string(), "duplicate protocol roles entry client");
    let branch = |label: &str| BranchInput {
        label: label.to_string(),
        steps: Vec::new(),
    };
    assert!(validate_unique_branch_labels(&[branch("ok"), branch("retry")]).is_ok());
    assert!(validate_unique_branch_labels(&[branch("ok"), branch("ok")]).is_err());
    assert!(validate_refs(&[content_ref('1')], "authority").is_ok());
    assert!(validate_refs(&["blake3:".to_string()], "authority").is_err());
    let role_label = molten_preserves_core::view::FieldLabel("role");
    assert!(require_member("client", &names(&["client"]), role_label).is_ok());
    let error = require_member("x", &names(&["client"]), role_label).expect_err("member");
    assert_eq!(error.to_string(), "unknown role: x");
}

type Value = molten_preserves_core::model::PackedValue;
type Integer = molten_preserves_core::model::signed::PackedInteger;

const TWO_POW_200: &str = "1606938044258990275541962092341162602522202993782792835301376";

/// A big-endian two's-complement integer: `lead` then `zeros` zero bytes.
fn integer(lead: u8, zeros: usize) -> Integer {
    let mut bytes = vec![lead];
    bytes.extend(core::iter::repeat_n(0, zeros));
    Integer::from_be_bytes(&bytes).expect("minimal integer")
}

/// 2^64, -1, +2^200, and -2^200 with the decimal text the shell rendered for each.
fn out_of_range() -> [(Integer, String); 4] {
    [
        (integer(0x01, 8), "18446744073709551616".to_string()),
        (Integer::from(-1i128), "-1".to_string()),
        (integer(0x01, 25), TWO_POW_200.to_string()),
        (integer(0xff, 25), format!("-{TWO_POW_200}")),
    ]
}

fn endpoint_with_role_id(role_id: Value) -> Value {
    let named = |label: &str, field: Value| molten_preserves_core::build::record(label, vec![field]);
    molten_preserves_core::build::record("protocol-endpoint-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROTOCOL_ENDPOINT_SCHEMA),
        named("protocol", molten_preserves_core::build::string(content_ref('7'))),
        named("role", molten_preserves_core::build::string("client")),
        named("role-id", role_id),
        molten_preserves_core::build::record("state", Vec::new()),
        named("checks", molten_preserves_core::build::sequence(Vec::new())),
    ])
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn out_of_range_integers_keep_the_shell_messages() {
    for (value, text) in out_of_range() {
        assert_eq!(decimal(&value), text);
        let expected = format!("u64 out of range for role-id: The value {text} is out of range");
        let error = required_u64(&Value::SignedInteger(value.clone()), "role-id").expect_err("out of range");
        assert_eq!(error.to_string(), expected);
        let parsed = crate::conversation::parse_role_projection(&endpoint_with_role_id(Value::SignedInteger(value)));
        assert_eq!(parsed.expect_err("endpoint").rendered(), format!("invalid harness artifact: {expected}"));
    }
}

#[test]
fn non_integers_and_admitted_integers() {
    let string = molten_preserves_core::build::string("x");
    assert_eq!(required_u64(&string, "role-id").expect_err("string").to_string(), "expected u64 for role-id");
    let parsed = crate::conversation::parse_role_projection(&endpoint_with_role_id(string));
    assert_eq!(parsed.expect_err("endpoint").rendered(), "invalid harness artifact: expected u64 for role-id");
    assert_eq!(required_u64(&molten_preserves_core::build::u64_value(u64::MAX), "role-id"), Ok(u64::MAX));
    assert_eq!(required_u64(&molten_preserves_core::build::u64_value(0), "role-id"), Ok(0));
}

#[test]
fn wide_integers_render_by_long_division() {
    assert_eq!(wide_decimal(&integer(0x01, 25)), TWO_POW_200);
    assert_eq!(wide_decimal(&integer(0xff, 25)), format!("-{TWO_POW_200}"));
    assert_eq!(negated(&[0xff, 0x00, 0x00]), vec![0x01, 0x00, 0x00]);
    assert_eq!(negated(&[0x80]), vec![0x80]);
    assert_eq!(negated(&[0xff, 0xff]), vec![0x00, 0x01]);
}

// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[hegel::test(test_cases = 64)]
fn long_division_matches_native_formatting(tc: hegel::TestCase) {
    let value = tc.draw(hegel::generators::integers::<i128>());
    assert_eq!(wide_decimal(&Integer::from(value)), value.to_string());
    assert_eq!(decimal(&Integer::from(value)), value.to_string());
}
