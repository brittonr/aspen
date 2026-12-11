use super::*;

pub(super) const SCHEMA_FIELD: BoundaryFieldSpec = BoundaryFieldSpec {
    label: "schema-id",
    kind: BoundaryFieldKind::SchemaId,
};

pub(super) const NODE_CONTROL_INGRESS_BOUNDARY_FIELDS: &[BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    BoundaryFieldSpec {
        label: "transport",
        kind: BoundaryFieldKind::NonEmptyStringRecord,
    },
    BoundaryFieldSpec {
        label: "topic",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "from-peer",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "to-node",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "sequence",
        kind: BoundaryFieldKind::NonEmptyStringRecord,
    },
    BoundaryFieldSpec {
        label: "operation",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "request-ref",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "request",
        kind: BoundaryFieldKind::AnyRecord,
    },
    BoundaryFieldSpec {
        label: "peer-bootstrap",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "authority",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "policy",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "resource",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "evidence",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "checks",
        kind: BoundaryFieldKind::ChecksRecord,
    },
];

pub(super) const PLUGIN_HOSTCALL_RECEIPT_BOUNDARY_FIELDS: &[BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    BoundaryFieldSpec {
        label: "decision",
        kind: BoundaryFieldKind::DecisionRecord,
    },
    BoundaryFieldSpec {
        label: "plugin",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "manifest",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "operation",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "hostcall",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "executor",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "effect",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "authority",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "capability-grants",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "resource",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "evaluation-turn",
        kind: BoundaryFieldKind::U64Record,
    },
    BoundaryFieldSpec {
        label: "diagnostics",
        kind: BoundaryFieldKind::StringSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "checks",
        kind: BoundaryFieldKind::ChecksRecord,
    },
];

pub(super) const PLUGIN_EXTENSION_CONTRACT_BOUNDARY_FIELDS: &[BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    BoundaryFieldSpec {
        label: "extension-id",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "version",
        kind: BoundaryFieldKind::NonEmptyStringRecord,
    },
    BoundaryFieldSpec {
        label: "host-abi",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "lifecycle",
        kind: BoundaryFieldKind::UniqueStringSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "hostcalls",
        kind: BoundaryFieldKind::HostcallDescriptorsRecord,
    },
    BoundaryFieldSpec {
        label: "conformance",
        kind: BoundaryFieldKind::ConformanceRecord,
    },
    BoundaryFieldSpec {
        label: "policy",
        kind: BoundaryFieldKind::NonEmptyRefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "supply-chain",
        kind: BoundaryFieldKind::NonEmptyRefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "profile",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "checks",
        kind: BoundaryFieldKind::ChecksRecord,
    },
];

pub(super) const RETENTION_RECEIPT_BOUNDARY_FIELDS: &[BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    BoundaryFieldSpec {
        label: "decision",
        kind: BoundaryFieldKind::DecisionRecord,
    },
    BoundaryFieldSpec {
        label: "action",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "object",
        kind: BoundaryFieldKind::ObjectRecord,
    },
    BoundaryFieldSpec {
        label: "class",
        kind: BoundaryFieldKind::StableIdRecord,
    },
    BoundaryFieldSpec {
        label: "requester",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "index",
        kind: BoundaryFieldKind::RefRecord,
    },
    BoundaryFieldSpec {
        label: "pins",
        kind: BoundaryFieldKind::UniqueRefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "retained",
        kind: BoundaryFieldKind::UniqueRefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "remote",
        kind: BoundaryFieldKind::UniqueRefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "tombstone",
        kind: BoundaryFieldKind::OptionalRefRecord,
    },
    BoundaryFieldSpec {
        label: "diagnostics",
        kind: BoundaryFieldKind::StringSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "policy",
        kind: BoundaryFieldKind::RefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "checks",
        kind: BoundaryFieldKind::ChecksRecord,
    },
];

pub(super) const EVIDENCE_CHAIN_SEGMENT_BUNDLE_BOUNDARY_FIELDS: &[BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    BoundaryFieldSpec {
        label: "chain",
        kind: BoundaryFieldKind::ChainRecord,
    },
    BoundaryFieldSpec {
        label: "anchor",
        kind: BoundaryFieldKind::OptionalRefRecord,
    },
    BoundaryFieldSpec {
        label: "head",
        kind: BoundaryFieldKind::OptionalRefRecord,
    },
    BoundaryFieldSpec {
        label: "artifacts",
        kind: BoundaryFieldKind::AnySequenceRecord,
    },
    BoundaryFieldSpec {
        label: "verify-receipts",
        kind: BoundaryFieldKind::UniqueRefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "checkpoints",
        kind: BoundaryFieldKind::UniqueRefSequenceRecord,
    },
    BoundaryFieldSpec {
        label: "checks",
        kind: BoundaryFieldKind::ChecksRecord,
    },
];

pub(super) const OPERATOR_RELEASE_EVIDENCE_BUNDLE_BOUNDARY_FIELDS: &[BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    BoundaryFieldSpec {
        label: "output-path",
        kind: BoundaryFieldKind::StringAndRefRecord,
    },
    BoundaryFieldSpec {
        label: "members",
        kind: BoundaryFieldKind::FileRefsRecord,
    },
    BoundaryFieldSpec {
        label: "dogfood",
        kind: BoundaryFieldKind::TwoRefsRecord,
    },
    BoundaryFieldSpec {
        label: "replay",
        kind: BoundaryFieldKind::TwoRefsRecord,
    },
    BoundaryFieldSpec {
        label: "nix",
        kind: BoundaryFieldKind::TwoRefsRecord,
    },
    BoundaryFieldSpec {
        label: "nextest",
        kind: BoundaryFieldKind::RefAndStringRecord,
    },
    BoundaryFieldSpec {
        label: "checks",
        kind: BoundaryFieldKind::ChecksRecord,
    },
];

pub const NODE_CONTROL_INGRESS_BOUNDARY_SCHEMA: BoundarySchemaSpec = BoundarySchemaSpec {
    family: "node-control-ingress-envelope",
    version: "v1",
    record_label: "node-control-ingress-envelope-v1",
    schema_id: NODE_CONTROL_INGRESS_ENVELOPE_SCHEMA,
    fields: NODE_CONTROL_INGRESS_BOUNDARY_FIELDS,
};
