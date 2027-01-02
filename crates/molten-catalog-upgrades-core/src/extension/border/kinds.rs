//! Field contracts of the plugin boundary schemas and the artifact whose identity names each
//! schema.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `preserves_schema::PRESERVES_SCHEMA_SPEC_VERSION` of the schema crate the shell pins.
const SCHEMA_SPEC_VERSION: &str = "0.4.2";

/// The contract of one record field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(crate) enum FieldKind {
    SchemaId,
    ChecksRecord,
    ConformanceRecord,
    DecisionRecord,
    HostcallDescriptorsRecord,
    NonEmptyRefSequenceRecord,
    NonEmptyStringRecord,
    RefRecord,
    RefSequenceRecord,
    StableIdRecord,
    StringSequenceRecord,
    UniqueStringSequenceRecord,
    U64Record,
}

impl FieldKind {
    fn name(self) -> &'static str {
        match self {
            Self::SchemaId => "schema-id",
            Self::ChecksRecord => "checks-record",
            Self::ConformanceRecord => "conformance-record",
            Self::DecisionRecord => "decision-record",
            Self::HostcallDescriptorsRecord => "hostcall-descriptors-record",
            Self::NonEmptyRefSequenceRecord => "non-empty-ref-sequence-record",
            Self::NonEmptyStringRecord => "non-empty-string-record",
            Self::RefRecord => "ref-record",
            Self::RefSequenceRecord => "ref-sequence-record",
            Self::StableIdRecord => "stable-id-record",
            Self::StringSequenceRecord => "string-sequence-record",
            Self::UniqueStringSequenceRecord => "unique-string-sequence-record",
            Self::U64Record => "u64-record",
        }
    }

    fn constraints(self) -> &'static [&'static str] {
        match self {
            Self::SchemaId => &["schema-id", "exact-current-schema"],
            Self::ChecksRecord => &["record", "checks", "unique-check-names", "known-check-status"],
            Self::ConformanceRecord => &["record", "positive-negative-property-refs"],
            Self::DecisionRecord => &["record", "string", "decision-pass-or-deny"],
            Self::HostcallDescriptorsRecord => &[
                "record",
                "sequence",
                "unique-operation-descriptor",
                "typed-embedded-record",
            ],
            Self::NonEmptyRefSequenceRecord => &["record", "sequence", "content-ref-items", "non-empty"],
            Self::NonEmptyStringRecord => &["record", "string", "non-empty"],
            Self::RefRecord => &["record", "content-ref"],
            Self::RefSequenceRecord => &["record", "sequence", "content-ref-items"],
            Self::StableIdRecord => &["record", "string", "stable-id"],
            Self::StringSequenceRecord => &["record", "sequence", "string-items"],
            Self::UniqueStringSequenceRecord => &["record", "sequence", "string-items", "unique"],
            Self::U64Record => &["record", "u64"],
        }
    }
}

/// One boundary schema: its family, record label, schema id, and field contracts.
pub(crate) struct Spec {
    pub(crate) family: &'static str,
    pub(crate) record_label: &'static str,
    pub(crate) schema_id: &'static str,
    /// The record arity: the number of field contracts.
    pub(crate) arity: u64,
    pub(crate) fields: &'static [(&'static str, FieldKind)],
}

pub(crate) const HOSTCALL_RECEIPT: Spec = Spec {
    family: "plugin-hostcall-receipt",
    record_label: "plugin-hostcall-receipt-v1",
    schema_id: PLUGIN_HOSTCALL_RECEIPT_SCHEMA,
    arity: PLUGIN_HOSTCALL_RECEIPT_ARITY,
    fields: &[
        ("schema-id", FieldKind::SchemaId),
        ("decision", FieldKind::DecisionRecord),
        ("plugin", FieldKind::RefRecord),
        ("manifest", FieldKind::RefRecord),
        ("operation", FieldKind::StableIdRecord),
        ("hostcall", FieldKind::RefRecord),
        ("executor", FieldKind::RefRecord),
        ("effect", FieldKind::RefRecord),
        ("authority", FieldKind::RefSequenceRecord),
        ("capability-grants", FieldKind::RefSequenceRecord),
        ("resource", FieldKind::RefSequenceRecord),
        ("evaluation-turn", FieldKind::U64Record),
        ("diagnostics", FieldKind::StringSequenceRecord),
        ("checks", FieldKind::ChecksRecord),
    ],
};

pub(crate) const CONTRACT: Spec = Spec {
    family: "plugin-extension-contract",
    record_label: "plugin-extension-contract-v1",
    schema_id: PLUGIN_EXTENSION_CONTRACT_SCHEMA,
    arity: PLUGIN_CONTRACT_ARITY,
    fields: &[
        ("schema-id", FieldKind::SchemaId),
        ("extension-id", FieldKind::StableIdRecord),
        ("version", FieldKind::NonEmptyStringRecord),
        ("host-abi", FieldKind::StableIdRecord),
        ("lifecycle", FieldKind::UniqueStringSequenceRecord),
        ("hostcalls", FieldKind::HostcallDescriptorsRecord),
        ("conformance", FieldKind::ConformanceRecord),
        ("policy", FieldKind::NonEmptyRefSequenceRecord),
        ("supply-chain", FieldKind::NonEmptyRefSequenceRecord),
        ("profile", FieldKind::StableIdRecord),
        ("checks", FieldKind::ChecksRecord),
    ],
};

impl Spec {
    /// The `preserves-boundary-schema-artifact-v1` value whose identity names this schema.
    pub(crate) fn artifact_value(&self) -> PackedValue {
        let fields = self.fields.iter().map(|(label, kind)| field_value(label, *kind)).collect();
        record("preserves-boundary-schema-artifact-v1", vec![
            tagged_text(molten_preserves_core::view::FieldLabel("family"), self.family),
            tagged_text(molten_preserves_core::view::FieldLabel("version"), "v1"),
            tagged_text(molten_preserves_core::view::FieldLabel("preserves-schema-version"), SCHEMA_SPEC_VERSION),
            tagged_text(molten_preserves_core::view::FieldLabel("record-label"), self.record_label),
            tagged_text(molten_preserves_core::view::FieldLabel("schema-id"), self.schema_id),
            tagged("arity", u64_value(self.arity)),
            tagged("fields", sequence(fields)),
        ])
    }
}

fn field_value(label: &str, kind: FieldKind) -> PackedValue {
    let constraints = kind.constraints().iter().map(string).collect();
    record("field", vec![
        tagged_text(molten_preserves_core::view::FieldLabel("label"), label),
        tagged_text(molten_preserves_core::view::FieldLabel("kind"), kind.name()),
        tagged("constraints", sequence(constraints)),
    ])
}
