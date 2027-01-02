//! Differential check of the kernel's plugin boundary frames against the rail's boundary-schema
//! validator, which the hostcall-receipt and contract parsers ran before the extraction.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_catalog_upgrades_core::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

type Rail = crate::codec::BoundarySchemaSpec;

fn token(label: &str) -> String {
    molten_preserves_core::build::content_ref_from_bytes(label.as_bytes())
}

fn tagged(label: &str, value: PackedValue) -> PackedValue {
    record(label, vec![value])
}

/// Replacement values that break each field kind in a different way.
fn replacements() -> Vec<PackedValue> {
    let text = |value: &str| tagged("x", string(value));
    let huge = PackedValue::from(u128::MAX);
    let items = vec![
        string("not-a-record"),
        record("wrong", Vec::new()),
        sequence(Vec::new()),
        PackedValue::from(7_u64),
        huge.clone(),
        PackedValue::from(-1_i64),
        text("bare"),
        tagged("decision", string("maybe")),
        tagged("operation", string("bad id!")),
        tagged("plugin", string("blake3:NOT")),
        tagged("authority", refs_sequence(&[token("dup"), token("dup")])),
        tagged("evaluation-turn", huge),
        tagged("evaluation-turn", string("7")),
        tagged("diagnostics", sequence(vec![PackedValue::from(1_u64)])),
        tagged("version", string("")),
        tagged("lifecycle", refs_sequence(&["start", "start"])),
        tagged("policy", sequence(Vec::new())),
        tagged("profile", string("Production profile")),
        tagged("conformance", string("x")),
        record("conformance", vec![tagged("positive", string("blake3:00")), string("a"), string("b")]),
        molten_preserves_core::build::checks_value(&[("a", "pass"), ("a", "pass")]),
        molten_preserves_core::build::checks_value(&[("a", "unknown")]),
        molten_preserves_core::build::symbol("schema"),
        string("molten.plugin.hostcall-receipt.v0"),
    ];
    debug_assert!(!items.is_empty());
    debug_assert_eq!(items.len(), 24);
    items
}

fn with_field(value: &PackedValue, index: usize, replacement: PackedValue) -> PackedValue {
    let PackedValue::Record(record) = value else {
        return value.clone();
    };
    let mut fields = record.fields.clone();
    fields[index] = replacement;
    PackedValue::record((*record.label).clone(), fields)
}

fn field(value: &PackedValue, index: usize) -> PackedValue {
    let PackedValue::Record(record) = value else {
        return value.clone();
    };
    record.fields[index].clone()
}

fn kernel_outcome(
    check: fn(&PackedValue) -> molten_catalog_upgrades_core::failure::Result<()>,
    value: &PackedValue,
) -> Result<(), String> {
    check(value).map_err(|error| crate::failures::Failure::from_kernel(error).to_string())
}

fn rail_outcome(spec: &Rail, value: &PackedValue) -> Result<(), String> {
    let io = crate::codec::iovalue_from_packed(value).expect("value as IOValue");
    crate::codec::validate_boundary_schema(&io, spec).map(|_| ()).map_err(|error| error.to_string())
}

fn contract_value() -> PackedValue {
    super::fixtures::storage_contract(super::fixtures::StorageContractSpec {
        profile: extension::PLUGIN_PROFILE_PRODUCTION,
        version: "1.0.0",
    })
    .value
}

fn receipt_value() -> PackedValue {
    let contract = super::fixtures::storage_contract(super::fixtures::StorageContractSpec {
        profile: extension::PLUGIN_PROFILE_PRODUCTION,
        version: "1.0.0",
    });
    let manifest_value = super::fixtures::manifest_value_with_refs(core::slice::from_ref(&contract.contract_ref));
    super::fixtures::grant_hostcall_value(&manifest_value, &contract)
}

/// Every single-field mutation of `value` is accepted or denied identically, with the same text.
fn assert_same_frame(
    value: &PackedValue,
    spec: &Rail,
    check: fn(&PackedValue) -> molten_catalog_upgrades_core::failure::Result<()>,
    extra: &[(usize, PackedValue)],
) -> u32 {
    assert_eq!(kernel_outcome(check, value), Ok(()));
    assert_eq!(rail_outcome(spec, value), Ok(()));
    let PackedValue::Record(frame) = value else {
        panic!("boundary value is a record");
    };
    let mut denials = 0_u32;
    let generic = (0..frame.fields.len()).flat_map(|index| replacements().into_iter().map(move |value| (index, value)));
    for (index, replacement) in generic.chain(extra.iter().cloned()) {
        let mutated = with_field(value, index, replacement);
        let kernel = kernel_outcome(check, &mutated);
        assert_eq!(kernel, rail_outcome(spec, &mutated), "field {index}: {mutated:?}");
        denials += u32::from(kernel.is_err());
    }
    let relabeled = record("plugin-other-v1", Vec::new());
    assert_eq!(kernel_outcome(check, &relabeled), rail_outcome(spec, &relabeled));
    denials
}

#[test]
fn kernel_frames_use_the_rail_schema_refs() {
    let rail = [
        crate::codec::boundary_schema_ref(&crate::codec::PLUGIN_HOSTCALL_RECEIPT_BOUNDARY_SCHEMA),
        crate::codec::boundary_schema_ref(&crate::codec::PLUGIN_EXTENSION_CONTRACT_BOUNDARY_SCHEMA),
    ]
    .map(|reference| reference.expect("rail schema ref").as_str().to_owned());
    assert_eq!(extension::border::schema_refs(), rail);
}

#[test]
fn hostcall_receipt_frame_matches_the_rail() {
    let value = receipt_value();
    let spec = &crate::codec::PLUGIN_HOSTCALL_RECEIPT_BOUNDARY_SCHEMA;
    let denials = assert_same_frame(&value, spec, extension::border::check_hostcall_receipt, &[]);
    assert!(denials > 200, "only {denials} mutations were denied");
}

/// Mutations inside one hostcall descriptor of the contract.
fn descriptor_mutations(contract: &PackedValue) -> Vec<(usize, PackedValue)> {
    let hostcalls = field(contract, 5);
    let descriptors = field(&hostcalls, 0);
    let PackedValue::Sequence(items) = &descriptors else {
        panic!("descriptors are a sequence");
    };
    debug_assert!(!items.is_empty());
    let descriptor = items[0].clone();
    let doubled = tagged("hostcalls", sequence(vec![descriptor.clone(), descriptor.clone()]));
    let mut mutations = vec![(5, doubled), (5, tagged("hostcalls", sequence(vec![string("x")])))];
    let breaks = [
        tagged("operation", string("Storage.read")),
        tagged("descriptor", string("blake3:00")),
        tagged("authority", sequence(Vec::new())),
        tagged("resource", refs_sequence(&[token("dup"), token("dup")])),
        tagged("replay", string("sometimes")),
        tagged("errors", sequence(Vec::new())),
        string("x"),
    ];
    for index in 0..9 {
        for replacement in breaks.iter().cloned() {
            let mutated = with_field(&descriptor, index, replacement);
            mutations.push((5, tagged("hostcalls", sequence(vec![mutated]))));
        }
    }
    debug_assert!(mutations.len() > 2);
    mutations
}

#[test]
fn contract_frame_matches_the_rail() {
    let value = contract_value();
    let spec = &crate::codec::PLUGIN_EXTENSION_CONTRACT_BOUNDARY_SCHEMA;
    let extra = descriptor_mutations(&value);
    let denials = assert_same_frame(&value, spec, extension::border::check_contract, &extra);
    assert!(denials > 200, "only {denials} mutations were denied");
}
