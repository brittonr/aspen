use super::*;

#[path = "cases.rs"]
mod cases;

use self::cases::*;

/// The kernel's comparison receipt is byte-identical to the receipt the shell built with the
/// rail's `IOValue` builders before the extraction.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
#[test]
fn comparison_receipt_bytes_match_the_rail_encoding() {
    let bool_value = crate::preserves_rail::bool_value;
    let record = crate::preserves_rail::record;
    let sequence = crate::preserves_rail::sequence;
    let string = |value: &str| crate::preserves_rail::string(value);

    let field = EvidenceField {
        path: "bundle".to_string(),
        value: local_ref("bundle"),
        is_ref: true,
    };
    let kernel = comparison_value(WORKFLOW, "pass", &[], std::slice::from_ref(&field)).expect("comparison value");
    let check = |name: &str| record("check", vec![string(name), string("pass")]);
    let expected = record("deterministic-drift-comparison-v1", vec![
        string(molten_evidence_proof_core::drift::DRIFT_COMPARISON_SCHEMA),
        record("decision", vec![string("pass")]),
        record("workflow", vec![string(WORKFLOW)]),
        record("normalized-fields", vec![sequence(vec![record("field", vec![
            record("path", vec![string("bundle")]),
            record("value", vec![string(&field.value)]),
            record("ref", vec![bool_value(true)]),
        ])])]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("checks", vec![sequence(vec![
            check("canonical-ref-comparison"),
            check("declared-variance-only"),
            check("retry-does-not-mask-drift"),
        ])]),
    ]);
    assert_eq!(
        crate::preserves_rail::canonical_bytes(&kernel).expect("kernel bytes"),
        crate::preserves_rail::canonical_bytes(&expected).expect("rail bytes")
    );
}
