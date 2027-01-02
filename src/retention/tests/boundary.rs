//! Differential check of the kernel's retention-receipt frame against the rail's boundary-schema
//! validator, which `parse_receipt` ran before the extraction.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use molten_preserves_core::model::*;

/// The rail's denial prefix: `Failure::invalid_harness` display plus the family the rail's
/// `validate_boundary_schema` names.
const DENY: &str = "invalid harness artifact: retention-receipt schema validation deny:";

fn token(label: &str) -> String {
    molten_retention_core::guard::synthetic_ref(label)
}

/// The linked refs a baseline receipt carries beyond its fixed fields.
struct Links {
    retained: Vec<String>,
    remote: Vec<String>,
    tombstone: Option<String>,
}

fn receipt_value(links: &Links) -> PackedValue {
    let pins = vec![token("pin-a"), token("pin-b")];
    let policy = vec![token("policy")];
    let receipt = molten_retention_core::holds::verdict::build_receipt(
        molten_retention_core::holds::verdict::ReceiptBuildInput {
            decision: "pass",
            action: molten_retention_core::vocab::ACTION_DELETE,
            object_ref: &token("object"),
            object_kind: "chunk",
            retention_class: molten_retention_core::vocab::CLASS_DURABLE_VALUE,
            requester_ref: &token("requester"),
            index_ref: &token("index"),
            pin_refs: &pins,
            retained_refs: &links.retained,
            remote_refs: &links.remote,
            policy_refs: &policy,
            evidence_refs: &[],
            tombstone_ref: links.tombstone.as_deref(),
            diagnostics: &["note".to_string()],
        },
    )
    .expect("build receipt");
    assert!(!receipt.receipt_ref.is_empty());
    assert_eq!(receipt.decision, "pass");
    receipt.value
}

/// A tombstone-bound receipt with no retained or remote refs, and an unbound one with both.
fn baselines() -> [PackedValue; 2] {
    [
        receipt_value(&Links {
            retained: Vec::new(),
            remote: Vec::new(),
            tombstone: Some(token("tombstone")),
        }),
        receipt_value(&Links {
            retained: vec![token("retained")],
            remote: vec![token("remote-a"), token("remote-b")],
            tombstone: None,
        }),
    ]
}

fn text(value: &str) -> PackedValue {
    molten_preserves_core::build::string(value)
}

fn tagged(label: &str, value: PackedValue) -> PackedValue {
    molten_preserves_core::build::record(label, vec![value])
}

fn checks_of(items: Vec<PackedValue>) -> PackedValue {
    tagged("checks", molten_preserves_core::build::sequence(items))
}

/// Labeled replacement values that break each field kind in a different way; the two the rail
/// accepts are `ACCEPTED`.
fn replacements() -> Vec<(&'static str, PackedValue)> {
    let number = molten_preserves_core::build::u64_value;
    let dup = [token("dup"), token("dup")];
    let cases = vec![
        ("bare string", text("not-a-record")),
        ("wrong label", molten_preserves_core::build::record("wrong", Vec::new())),
        ("empty sequence", molten_preserves_core::build::sequence(Vec::new())),
        ("number", number(7)),
        ("bad decision", tagged("decision", text("maybe"))),
        ("bad action", tagged("action", text("bad action!"))),
        ("bad requester ref", tagged("requester", text("blake3:NOT"))),
        (
            "object bad ref",
            molten_preserves_core::build::record("object", vec![text("blake3:NOT"), text("chunk")]),
        ),
        (
            "object number kind",
            molten_preserves_core::build::record("object", vec![text(&token("o")), number(7)]),
        ),
        ("duplicate pins", tagged("pins", molten_preserves_core::build::refs_sequence(&dup))),
        ("pins bad ref item", tagged("pins", molten_preserves_core::build::refs_sequence(&["blake3:NOT"]))),
        ("policy number item", tagged("policy", molten_preserves_core::build::sequence(vec![number(3)]))),
        ("duplicate policy", tagged("policy", molten_preserves_core::build::refs_sequence(&dup))),
        ("bare tombstone", tagged("tombstone", text("bare"))),
        ("tombstone bad ref", tagged("tombstone", tagged("some", text("blake3:xyz")))),
        ("tombstone some number", tagged("tombstone", tagged("some", number(5)))),
        ("none tombstone", tagged("tombstone", molten_preserves_core::identity::optional_ref_value(None))),
        ("number diagnostic", tagged("diagnostics", molten_preserves_core::build::sequence(vec![number(1)]))),
        ("duplicate check", molten_preserves_core::build::checks_value(&[("a", "pass"), ("a", "pass")])),
        ("unknown check status", molten_preserves_core::build::checks_value(&[("a", "unknown")])),
        ("check item not a check", checks_of(vec![text("not-a-check")])),
        (
            "check number name",
            checks_of(vec![molten_preserves_core::build::record("check", vec![
                number(1),
                text("pass"),
            ])]),
        ),
        ("schema symbol", molten_preserves_core::build::symbol("schema")),
        ("stale schema", text("molten.retention.receipt.v0")),
    ];
    assert_eq!(dup[0], dup[1]);
    assert!(!cases.is_empty());
    cases
}

/// The only (field, replacement) mutations the rail accepts: a `<none>` tombstone and a policy
/// sequence with a repeated ref (policy, unlike pins/retained/remote, is not unique).
const ACCEPTED: [(usize, &str); 2] = [(10, "none tombstone"), (12, "duplicate policy")];

fn with_field(value: &PackedValue, index: usize, replacement: PackedValue) -> PackedValue {
    let PackedValue::Record(record) = value else {
        return value.clone();
    };
    let mut fields = record.fields.clone();
    fields[index] = replacement;
    PackedValue::record((*record.label).clone(), fields)
}

fn replaced(value: &PackedValue, index: usize, label: &str) -> PackedValue {
    let (_, replacement) = replacements().into_iter().find(|(name, _)| *name == label).expect("replacement label");
    with_field(value, index, replacement)
}

fn kernel_outcome(value: &PackedValue) -> Result<(), String> {
    molten_retention_core::holds::frame::check_receipt_boundary(value)
        .map_err(|error| crate::failures::Failure::from_kernel(error).to_string())
}

fn rail_outcome(value: &PackedValue) -> Result<(), String> {
    let io = crate::codec::iovalue_from_packed(value).expect("receipt as IOValue");
    crate::codec::validate_boundary_schema(&io, &crate::codec::RETENTION_RECEIPT_BOUNDARY_SCHEMA)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn schema_ref() -> String {
    crate::codec::boundary_schema_ref(&crate::codec::RETENTION_RECEIPT_BOUNDARY_SCHEMA)
        .expect("rail boundary schema ref")
        .as_str()
        .to_string()
}

#[test]
fn kernel_receipt_frame_uses_the_rail_schema_ref() {
    let missing = molten_preserves_core::build::record("retention-receipt-v1", Vec::new());
    let expected = format!("{DENY} expected <retention-receipt-v1 ...> with arity 14 using schema {}", schema_ref());
    assert_eq!(kernel_outcome(&missing), Err(expected.clone()));
    assert_eq!(rail_outcome(&missing), Err(expected));
}

/// The (field, replacement) mutations of `receipt` the rail accepts, after checking that the
/// kernel gives the rail's exact outcome for every mutation.
fn differential_acceptances(receipt: &PackedValue) -> Vec<(usize, &'static str)> {
    let mutations = (0..14).flat_map(move |index| {
        replacements()
            .into_iter()
            .map(move |(label, replacement)| (index, label, with_field(receipt, index, replacement)))
    });
    mutations
        .filter_map(|(index, label, mutated)| {
            let rail = rail_outcome(&mutated);
            assert_eq!(kernel_outcome(&mutated), rail, "field {index} {label}: {mutated:?}");
            rail.is_ok().then_some((index, label))
        })
        .collect()
}

#[test]
fn kernel_receipt_frame_accepts_and_denies_exactly_like_the_rail() {
    for receipt in baselines() {
        assert_eq!(kernel_outcome(&receipt), Ok(()));
        assert_eq!(rail_outcome(&receipt), Ok(()));
        assert_eq!(differential_acceptances(&receipt), ACCEPTED);
    }
    let relabeled = molten_preserves_core::build::record("retention-receipt-v2", Vec::new());
    assert_eq!(kernel_outcome(&relabeled), rail_outcome(&relabeled));
}

#[test]
fn kernel_receipt_frame_denies_an_extra_field_like_the_rail() {
    let [receipt, _] = baselines();
    let PackedValue::Record(record) = &receipt else {
        panic!("receipt is a record");
    };
    let mut fields = record.fields.clone();
    fields.push(text("extra"));
    let extended = PackedValue::record((*record.label).clone(), fields);
    let expected = format!("{DENY} expected <retention-receipt-v1 ...> with arity 14 using schema {}", schema_ref());
    assert_eq!(rail_outcome(&extended), Err(expected));
    assert_eq!(kernel_outcome(&extended), rail_outcome(&extended));
}

/// Mutations whose rail denial ends at the schema ref, with the field text each must reach.
const EXACT_DENIALS: [(usize, &str, &str); 4] = [
    (3, "object number kind", "field object expected string"),
    (10, "tombstone some number", "field tombstone expected canonical content ref string"),
    (13, "check item not a check", "field checks expected <check string string>"),
    (13, "check number name", "field check name expected string"),
];

/// Mutations whose rail denial appends the ref parser's error after the schema ref.
const REF_DENIALS: [(usize, &str, &str); 3] = [
    (3, "object bad ref", "field object"),
    (7, "pins bad ref item", "field pins"),
    (10, "tombstone bad ref", "field tombstone"),
];

#[test]
fn replacements_reach_each_frame_branch_the_rail_names() {
    let reference = schema_ref();
    for receipt in baselines() {
        for (index, label, detail) in EXACT_DENIALS {
            let expected = format!("{DENY} {detail} using schema {reference}");
            assert_eq!(rail_outcome(&replaced(&receipt, index, label)), Err(expected), "{label}");
        }
        for (index, label, field) in REF_DENIALS {
            let denial = rail_outcome(&replaced(&receipt, index, label)).expect_err(label);
            let prefix = format!("{DENY} {field} expected canonical content ref string using schema {reference}: ");
            assert!(denial.starts_with(&prefix), "{label}: {denial}");
        }
        let policy_item = rail_outcome(&replaced(&receipt, 12, "policy number item"));
        let expected = format!("{DENY} field policy expected canonical content ref string using schema {reference}");
        assert_eq!(policy_item, Err(expected));
    }
}
