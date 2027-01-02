// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! Receipt reads and the `retention-receipt` boundary schema denials.

use super::*;

/// The identity of the `retention-receipt` boundary schema artifact the shell validator names.
const SCHEMA_REF: &str = "blake3:f7a12d7b7d545ceb6b14a964125465de50578493f4a73f3eda492ee5759b130b";
const PREFIX: &str = "retention-receipt schema validation deny: ";

fn denial(message: &str) -> KernelError {
    KernelError::invalid_harness(format!("{PREFIX}{message} using schema {SCHEMA_REF}"))
}

fn replaced(value: &PackedValue, index: usize, field: PackedValue) -> PackedValue {
    let PackedValue::Record(record) = value else {
        panic!("expected a record");
    };
    let mut fields = record.fields.clone();
    fields[index] = field;
    PackedValue::record((*record.label).clone(), fields)
}

fn sample_receipt() -> Receipt {
    let refs = vec![token("policy")];
    let receipt = build_receipt(ReceiptBuildInput {
        decision: "pass",
        action: ACTION_RETAIN,
        object_ref: &refs[0],
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        requester_ref: &refs[0],
        index_ref: &refs[0],
        pin_refs: &refs,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &refs,
        evidence_refs: &[],
        tombstone_ref: None,
        diagnostics: &[],
    })
    .expect("receipt");
    debug_assert_eq!(receipt.decision, "pass");
    debug_assert_eq!(receipt.action, ACTION_RETAIN);
    receipt
}

#[test]
fn read_receipt_round_trips_and_reports_missing_receipts() {
    let mut store = MemoryStore::default();
    let receipt = sample_receipt();
    let receipt_ref = store.insert(Directory::Receipts, &receipt.value);
    assert_eq!(read_receipt(&store, &receipt_ref), Ok(receipt));
    let missing = token("missing-receipt");
    let expected = format!("io error: missing receipts/{missing}");
    assert_eq!(read_receipt(&store, &missing), Err(PortError::Store(expected)));
}

#[test]
fn built_receipts_pass_and_short_records_name_the_schema_ref() {
    let receipt = sample_receipt();
    assert_eq!(check_receipt_boundary(&receipt.value), Ok(()));
    let empty = molten_preserves_core::build::record("retention-receipt-v1", Vec::new());
    let expected = denial("expected <retention-receipt-v1 ...> with arity 14");
    assert_eq!(check_receipt_boundary(&empty), Err(expected.clone()));
    assert_eq!(parse_receipt(&empty), Err(expected));
}

#[test]
fn each_field_contract_denies_with_the_shell_message() {
    let value = sample_receipt().value;
    let duplicate = token("duplicate");
    let record = molten_preserves_core::build::record;
    let string = molten_preserves_core::build::string;
    let duplicated = record("pins", vec![molten_preserves_core::build::refs_sequence(&[&duplicate, &duplicate])]);
    let some = record("tombstone", vec![record("some", vec![string("nope")])]);
    let cases = [
        (
            0,
            string("molten.other.v1"),
            denial("unsupported schema molten.other.v1 expected molten.retention.receipt.v1"),
        ),
        (
            1,
            record("decision", vec![string("maybe")]),
            KernelError::invalid_harness(format!(
                "{PREFIX}field decision expected decision using schema {SCHEMA_REF}: invalid harness artifact: unsupported decision maybe"
            )),
        ),
        (
            2,
            record("action", vec![string("bad action")]),
            KernelError::invalid_harness(format!(
                "{PREFIX}field action expected stable id using schema {SCHEMA_REF}: invalid harness artifact: action must contain only ASCII letters, digits, '_', '.', ':', or '-', got bad action"
            )),
        ),
        (5, record("requester", Vec::new()), denial("field requester must be <requester ...> with arity 1")),
        (7, duplicated, denial(&format!("field pins duplicate ref {duplicate}"))),
        (
            10,
            record("tombstone", vec![record("maybe", Vec::new())]),
            denial("field tombstone expected <none> or <some content-ref>"),
        ),
        (
            10,
            some,
            KernelError::invalid_harness(format!(
                "{PREFIX}field tombstone expected canonical content ref string using schema {SCHEMA_REF}: invalid harness artifact: content ref must start with blake3:, got nope"
            )),
        ),
    ];
    for (index, field, expected) in cases {
        let tampered = replaced(&value, index, field);
        assert_eq!(check_receipt_boundary(&tampered), Err(expected.clone()), "field {index}");
        assert_eq!(parse_receipt(&tampered), Err(expected), "field {index}");
    }
}

#[test]
fn duplicate_and_unknown_checks_are_denied() {
    let value = sample_receipt().value;
    let checks = |entries: &[(&str, &str)]| molten_preserves_core::build::checks_value(entries);
    let duplicated =
        replaced(&value, 13, checks(&[("reference-index-bound", "pass"), ("reference-index-bound", "pass")]));
    assert_eq!(check_receipt_boundary(&duplicated), Err(denial("duplicate check reference-index-bound")));
    let unknown = replaced(&value, 13, checks(&[("reference-index-bound", "maybe")]));
    assert_eq!(
        check_receipt_boundary(&unknown),
        Err(KernelError::invalid_harness(format!(
            "{PREFIX}unsupported check status using schema {SCHEMA_REF}: invalid harness artifact: unsupported check status maybe"
        )))
    );
}
