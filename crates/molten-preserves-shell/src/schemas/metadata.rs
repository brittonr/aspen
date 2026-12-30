use super::*;

pub(crate) fn boundary_field_contract_value(field: &BoundaryFieldSpec) -> IoValue {
    record("field", vec![
        record("label", vec![string(field.label)]),
        record("kind", vec![string(boundary_field_kind_name(field.kind))]),
        record("constraints", vec![sequence(
            boundary_field_constraints(field.kind).iter().map(|constraint| string(*constraint)).collect(),
        )]),
    ])
}

pub(crate) fn boundary_field_kind_name(kind: BoundaryFieldKind) -> &'static str {
    match kind {
        BoundaryFieldKind::SchemaId => "schema-id",
        BoundaryFieldKind::AnyRecord => "any-record",
        BoundaryFieldKind::AnySequenceRecord => "any-sequence-record",
        BoundaryFieldKind::ChainRecord => "chain-record",
        BoundaryFieldKind::ChecksRecord => "checks-record",
        BoundaryFieldKind::ConformanceRecord => "conformance-record",
        BoundaryFieldKind::DecisionRecord => "decision-record",
        BoundaryFieldKind::FileRefsRecord => "file-refs-record",
        BoundaryFieldKind::HostcallDescriptorsRecord => "hostcall-descriptors-record",
        BoundaryFieldKind::NonEmptyRefSequenceRecord => "non-empty-ref-sequence-record",
        BoundaryFieldKind::NonEmptyStringRecord => "non-empty-string-record",
        BoundaryFieldKind::ObjectRecord => "object-record",
        BoundaryFieldKind::OptionalRefRecord => "optional-ref-record",
        BoundaryFieldKind::RefAndStringRecord => "ref-and-string-record",
        BoundaryFieldKind::RefRecord => "ref-record",
        BoundaryFieldKind::RefSequenceRecord => "ref-sequence-record",
        BoundaryFieldKind::StableIdRecord => "stable-id-record",
        BoundaryFieldKind::StringAndRefRecord => "string-and-ref-record",
        BoundaryFieldKind::StringRecord => "string-record",
        BoundaryFieldKind::StringSequenceRecord => "string-sequence-record",
        BoundaryFieldKind::UniqueRefSequenceRecord => "unique-ref-sequence-record",
        BoundaryFieldKind::UniqueStringSequenceRecord => "unique-string-sequence-record",
        BoundaryFieldKind::TwoRefsRecord => "two-refs-record",
        BoundaryFieldKind::U64Record => "u64-record",
    }
}

pub(crate) fn boundary_field_constraints(kind: BoundaryFieldKind) -> &'static [&'static str] {
    match kind {
        BoundaryFieldKind::SchemaId => &["schema-id", "exact-current-schema"],
        BoundaryFieldKind::AnyRecord => &["record", "arity-one", "embedded-record"],
        BoundaryFieldKind::AnySequenceRecord => &["record", "arity-one", "sequence"],
        BoundaryFieldKind::ChainRecord => &["record", "chain-fields"],
        BoundaryFieldKind::ChecksRecord => &["record", "checks", "unique-check-names", "known-check-status"],
        BoundaryFieldKind::ConformanceRecord => &["record", "positive-negative-property-refs"],
        BoundaryFieldKind::DecisionRecord => &["record", "string", "decision-pass-or-deny"],
        BoundaryFieldKind::FileRefsRecord => &["record", "sequence", "file-ref-items"],
        BoundaryFieldKind::HostcallDescriptorsRecord => &[
            "record",
            "sequence",
            "unique-operation-descriptor",
            "typed-embedded-record",
        ],
        BoundaryFieldKind::NonEmptyRefSequenceRecord => &["record", "sequence", "content-ref-items", "non-empty"],
        BoundaryFieldKind::NonEmptyStringRecord => &["record", "string", "non-empty"],
        BoundaryFieldKind::ObjectRecord => &["record", "object-ref-and-kind"],
        BoundaryFieldKind::OptionalRefRecord => &["record", "optional-content-ref"],
        BoundaryFieldKind::RefAndStringRecord => &["record", "content-ref", "string"],
        BoundaryFieldKind::RefRecord => &["record", "content-ref"],
        BoundaryFieldKind::RefSequenceRecord => &["record", "sequence", "content-ref-items"],
        BoundaryFieldKind::StableIdRecord => &["record", "string", "stable-id"],
        BoundaryFieldKind::StringAndRefRecord => &["record", "string", "content-ref"],
        BoundaryFieldKind::StringRecord => &["record", "string"],
        BoundaryFieldKind::StringSequenceRecord => &["record", "sequence", "string-items"],
        BoundaryFieldKind::UniqueRefSequenceRecord => &["record", "sequence", "content-ref-items", "unique"],
        BoundaryFieldKind::UniqueStringSequenceRecord => &["record", "sequence", "string-items", "unique"],
        BoundaryFieldKind::TwoRefsRecord => &["record", "two-content-refs"],
        BoundaryFieldKind::U64Record => &["record", "u64"],
    }
}
