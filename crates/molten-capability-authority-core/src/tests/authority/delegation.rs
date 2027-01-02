//! Authority record building and parsing, admission, gatekeeper live refs, and revocation cleanup.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::delegation::*;
use crate::tests::support::*;

fn capabilities() -> Vec<Grant> {
    vec![Grant {
        capability: "read".to_string(),
        scope: "catalog:public".to_string(),
        attenuation: "scoped".to_string(),
    }]
}

fn context(keys: &[String]) -> PackedValue {
    context_value(ContextValueInput {
        subject_ref: &test_ref("principal"),
        capabilities: &capabilities(),
        delegation_refs: &test_refs("delegation"),
        not_before: Some(2),
        expires_at: Some(20),
        revocation_refs: &[],
        key_refs: keys,
        policy_refs: &test_refs("policy"),
        evidence_refs: &test_refs("evidence"),
    })
    .expect("context value")
}

struct RevocationSpec<'a> {
    target_kind: &'a str,
    target_ref: &'a str,
    effective_at: u64,
}

fn revocation(spec: RevocationSpec<'_>) -> PackedValue {
    revocation_value(RevocationValueInput {
        target_kind: spec.target_kind,
        target_ref: spec.target_ref,
        reason: "operator revoke",
        effective_at: spec.effective_at,
        issuer_ref: &test_ref("issuer"),
        evidence_refs: &[],
    })
    .expect("revocation value")
}

fn admission_input<'a>(context: &'a PackedValue, keys: &'a [String]) -> ContextAdmissionInput<'a> {
    ContextAdmissionInput {
        context_value: context,
        expected_principal_ref: "",
        requested_capability: "read",
        requested_scope: "catalog:public",
        logical_time: 5,
        minimum_epoch: 1,
        current_key_refs: keys,
        revocation_values: &[],
    }
}

/// `value` with field `index` of its top-level record replaced by `field`.
fn with_field(value: &PackedValue, index: usize, field: PackedValue) -> PackedValue {
    let PackedValue::Record(record) = value else {
        panic!("expected a record")
    };
    let mut fields = record.fields.clone();
    fields[index] = field;
    PackedValue::record((*record.label).clone(), fields)
}

fn denial(result: crate::denial::Result<impl core::fmt::Debug>) -> String {
    result.expect_err("expected a denial").to_string()
}

/// The context of the parity table's `context` row (`src/authority/parity/authority.rs`).
fn parity_context(capabilities: &[Grant], keys: &[String]) -> PackedValue {
    context_value(ContextValueInput {
        subject_ref: &test_ref("principal"),
        capabilities,
        delegation_refs: &test_refs("delegation"),
        not_before: Some(2),
        expires_at: Some(20),
        revocation_refs: &test_refs("prior-revocation"),
        key_refs: keys,
        policy_refs: &test_refs("policy"),
        evidence_refs: &test_refs("evidence"),
    })
    .expect("context value")
}

fn pinned(label: &str) -> &'static str {
    let row = super::goldens::EXPECTED.iter().find(|(name, _)| *name == label);
    row.map(|(_, reference)| *reference).unwrap_or_else(|| panic!("no pinned {label}"))
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn context_round_trips_and_its_identity_is_the_pinned_parity_ref() {
    let mut capabilities = capabilities();
    capabilities.push(Grant {
        capability: "write:put".to_string(),
        scope: "*".to_string(),
        attenuation: "unattenuated".to_string(),
    });
    let keys = vec![test_ref("key-a"), test_ref("key-b")];
    let value = parity_context(&capabilities, &keys);
    let parsed = parse_context(&value).expect("parse context");
    assert_eq!(parsed.context_ref, pinned("context"));
    assert_eq!(parsed.capabilities, capabilities);
    assert_eq!(parsed.key_refs, keys);
    assert_eq!((parsed.not_before, parsed.expires_at), (Some(2), Some(20)));
    assert_eq!(parsed.value, value);
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn record_parsers_deny_with_the_shell_messages() {
    let value = context(&test_refs("key"));
    let wrong_schema = with_field(&value, 0, string("molten.other.v1"));
    assert_eq!(
        denial(parse_context(&wrong_schema)),
        "expected authority context schema molten.authority.context.v1, got molten.other.v1"
    );
    assert_eq!(denial(parse_context(&string("x"))), "expected <authority-context-v1 ...>");
    let bad_validity = with_field(&value, 4, record("validity", vec![string("soon"), record("none", vec![])]));
    assert_eq!(denial(parse_context(&bad_validity)), "expected optional u64");
    let unchecked = with_field(&value, 9, record("checks", vec![sequence(vec![])]));
    assert_eq!(
        denial(parse_context(&unchecked)),
        "authority evidence missing passing revocation-checked-at-admission check"
    );
    let bad_subject = with_field(&value, 1, record("subjects", vec![string("x")]));
    assert_eq!(denial(parse_context(&bad_subject)), "expected <subject ...>");
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn revocation_times_outside_u64_render_the_preserves_out_of_range_text() {
    let target_key = test_ref("key");
    let value = revocation(RevocationSpec {
        target_kind: "key",
        target_ref: &target_key,
        effective_at: 3,
    });
    let above = with_field(&value, 3, record("effective-at", vec![PackedValue::from(u128::from(u64::MAX) + 1)]));
    assert_eq!(
        denial(parse_revocation(&above)),
        "u64 out of range for effective-at: The value 18446744073709551616 is out of range"
    );
    let negative = with_field(&value, 3, record("effective-at", vec![PackedValue::from(-1_i64)]));
    assert_eq!(
        denial(parse_revocation(&negative)),
        "u64 out of range for effective-at: The value -1 is out of range"
    );
    let text = with_field(&value, 3, record("effective-at", vec![string("3")]));
    assert_eq!(denial(parse_revocation(&text)), "expected u64 for effective-at");
    assert_eq!(parse_revocation(&value).expect("revocation").effective_at, 3);
}

// r[verify molten.authority.independent_currentness_and_revocation_bounds]
#[test]
fn admission_passes_current_keys_and_denies_a_stale_key() {
    let keys = test_refs("key");
    let value = context(&keys);
    let principal = test_ref("principal");
    let admitted = admit_context(ContextAdmissionInput {
        expected_principal_ref: &principal,
        ..admission_input(&value, &keys)
    })
    .expect("admission");
    assert_eq!(admitted.decision, "pass");
    assert_eq!(admitted.receipt.receipt_ref, canonical_hash(&admitted.receipt.value));
    let stale = admit_context(ContextAdmissionInput {
        expected_principal_ref: &principal,
        ..admission_input(&value, &test_refs("other-key"))
    })
    .expect("admission");
    assert_eq!(stale.decision, "fail");
    let live = gatekeeper_resolve_live_ref(ContextAdmissionInput {
        expected_principal_ref: &principal,
        ..admission_input(&value, &keys)
    })
    .expect("live ref");
    assert_eq!(live.live_ref, canonical_hash(&live.value));
    let denied = gatekeeper_resolve_live_ref(admission_input(&value, &keys));
    assert!(denied.is_err(), "an empty expected principal is not a reference");
}

// r[verify molten.authority.independent_currentness_and_revocation_bounds]
#[test]
fn cleanup_removes_only_assertions_bound_to_an_effective_assertion_bound_target() {
    let target = test_ref("context");
    let bound = |authority: &str| {
        record("authority-bound-assertion", vec![
            record("authority", vec![string(authority)]),
            record("value", vec![string("visible")]),
        ])
    };
    let assertions = vec![bound(&target), bound(&test_ref("other")), string("unbound")];
    let (remaining, receipt) = cleanup_for_revocation(
        &assertions,
        &revocation(RevocationSpec {
            target_kind: "authority-context",
            target_ref: &target,
            effective_at: 4,
        }),
        4,
        bound_principal_ref,
    )
    .expect("cleanup");
    assert_eq!(remaining, assertions[1..].to_vec());
    assert_eq!(receipt.decision, "pass");
    let not_consulted =
        |_: &PackedValue| -> Option<String> { panic!("bound authority read for a non-sweeping revocation") };
    let (kept, pending) = cleanup_for_revocation(
        &assertions,
        &revocation(RevocationSpec {
            target_kind: "authority-context",
            target_ref: &target,
            effective_at: 9,
        }),
        4,
        not_consulted,
    )
    .expect("pending cleanup");
    assert_eq!(kept, assertions);
    assert_eq!(pending.decision, "fail");
    let (unbound_kind, _) = cleanup_for_revocation(
        &assertions,
        &revocation(RevocationSpec {
            target_kind: "key",
            target_ref: &target,
            effective_at: 1,
        }),
        4,
        not_consulted,
    )
    .expect("key revocation cleanup");
    assert_eq!(unbound_kind, assertions);
}
