//! Differential check of the kernel's retention-receipt frame against the rail's boundary-schema
//! validator, which `parse_receipt` ran before the extraction.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use molten_preserves_core::model::*;

fn token(label: &str) -> String {
    molten_retention_core::guard::synthetic_ref(label)
}

fn receipt_value() -> PackedValue {
    let pins = vec![token("pin-a"), token("pin-b")];
    let policy = vec![token("policy")];
    molten_retention_core::holds::verdict::build_receipt(molten_retention_core::holds::verdict::ReceiptBuildInput {
        decision: "pass",
        action: molten_retention_core::vocab::ACTION_DELETE,
        object_ref: &token("object"),
        object_kind: "chunk",
        retention_class: molten_retention_core::vocab::CLASS_DURABLE_VALUE,
        requester_ref: &token("requester"),
        index_ref: &token("index"),
        pin_refs: &pins,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &policy,
        evidence_refs: &[],
        tombstone_ref: Some(&token("tombstone")),
        diagnostics: &["note".to_string()],
    })
    .expect("build receipt")
    .value
}

/// Replacement values that break each field kind in a different way.
fn replacements() -> Vec<PackedValue> {
    let text = |value: &str| molten_preserves_core::build::string(value);
    let tagged = |label: &str, value: PackedValue| molten_preserves_core::build::record(label, vec![value]);
    vec![
        text("not-a-record"),
        molten_preserves_core::build::record("wrong", Vec::new()),
        molten_preserves_core::build::sequence(Vec::new()),
        molten_preserves_core::build::u64_value(7),
        tagged("decision", text("maybe")),
        tagged("action", text("bad action!")),
        tagged("requester", text("blake3:NOT")),
        tagged("pins", molten_preserves_core::build::refs_sequence(&[token("dup"), token("dup")])),
        tagged("tombstone", text("bare")),
        tagged("tombstone", tagged("some", text("blake3:xyz"))),
        tagged(
            "diagnostics",
            molten_preserves_core::build::sequence(vec![molten_preserves_core::build::u64_value(1)]),
        ),
        molten_preserves_core::build::checks_value(&[("a", "pass"), ("a", "pass")]),
        molten_preserves_core::build::checks_value(&[("a", "unknown")]),
        molten_preserves_core::build::symbol("schema"),
        text("molten.retention.receipt.v0"),
    ]
}

fn with_field(value: &PackedValue, index: usize, replacement: PackedValue) -> PackedValue {
    let PackedValue::Record(record) = value else {
        return value.clone();
    };
    let mut fields = record.fields.clone();
    fields[index] = replacement;
    PackedValue::record((*record.label).clone(), fields)
}

fn kernel_outcome(value: &PackedValue) -> Result<(), String> {
    molten_retention_core::holds::frame::check_receipt_boundary(value)
        .map_err(|error| crate::error::Failure::from_kernel(error).to_string())
}

fn rail_outcome(value: &PackedValue) -> Result<(), String> {
    let io = crate::preserves_rail::iovalue_from_packed(value).expect("receipt as IOValue");
    crate::preserves_rail::validate_boundary_schema(&io, &crate::preserves_rail::RETENTION_RECEIPT_BOUNDARY_SCHEMA)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[test]
fn kernel_receipt_frame_uses_the_rail_schema_ref() {
    let reference =
        crate::preserves_rail::boundary_schema_ref(&crate::preserves_rail::RETENTION_RECEIPT_BOUNDARY_SCHEMA)
            .expect("rail boundary schema ref");
    let missing = molten_preserves_core::build::record("retention-receipt-v1", Vec::new());
    let denial = kernel_outcome(&missing).expect_err("arity denial");
    assert!(denial.ends_with(reference.as_str()), "{denial} names {}", reference.as_str());
}

#[test]
fn kernel_receipt_frame_accepts_and_denies_exactly_like_the_rail() {
    let receipt = receipt_value();
    assert_eq!(kernel_outcome(&receipt), Ok(()));
    assert_eq!(rail_outcome(&receipt), Ok(()));
    let mut denials = 0_u32;
    for index in 0..14 {
        for replacement in replacements() {
            let mutated = with_field(&receipt, index, replacement);
            let kernel = kernel_outcome(&mutated);
            assert_eq!(kernel, rail_outcome(&mutated), "field {index}: {mutated:?}");
            denials += u32::from(kernel.is_err());
        }
    }
    assert!(denials > 100, "only {denials} mutations were denied");
    let relabeled = molten_preserves_core::build::record("retention-receipt-v2", Vec::new());
    assert_eq!(kernel_outcome(&relabeled), rail_outcome(&relabeled));
}
