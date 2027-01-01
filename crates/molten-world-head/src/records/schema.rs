pub const WORLD_HEAD_CLAIM_RECORD: &str = "world-head-claim";
pub const WORLD_HEAD_STATE_RECORD: &str = "world-head-state";
pub const WORLD_HEAD_CONFLICT_RECORD: &str = "world-head-conflict";
pub const WORLD_HEAD_TRANSITION_RECEIPT_RECORD: &str = "world-head-transition-receipt";
pub(super) const WORLD_HEAD_STATE_FIELD_COUNT: u64 = 6;
pub(super) const TRANSITION_DECISION_ADMITTED: &str = "admitted";
pub(super) const TRANSITION_DECISION_DENIED: &str = "denied";
pub(super) const TRANSITION_DECISION_CONFLICT: &str = "conflict";
pub(super) const TRANSITION_DECISION_APPLIED: &str = "applied";
pub(super) const TRANSITION_DECISION_ALREADY_APPLIED: &str = "already-applied";
pub(super) const TRANSITION_DECISION_STALE: &str = "stale";
pub(super) const TRANSITION_DECISION_UNCERTAIN: &str = "uncertain";
const NON_CLAIM_COUNT: usize = 8;
const WORLD_HEAD_BOUNDARY_SCHEMA_COUNT: usize = 3;
const SCHEMA_FIELD: molten_preserves_shell::BoundaryFieldSpec = molten_preserves_shell::BoundaryFieldSpec {
    label: "schema-id",
    kind: molten_preserves_shell::BoundaryFieldKind::SchemaId,
};

macro_rules! boundary_field {
    ($label:literal, $kind:ident) => {
        molten_preserves_shell::BoundaryFieldSpec {
            label: $label,
            kind: molten_preserves_shell::BoundaryFieldKind::$kind,
        }
    };
}

const WORLD_HEAD_CLAIM_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("branch-id", StringRecord),
    boundary_field!("branch-class", StringRecord),
    boundary_field!("expected-head", OptionalRefRecord),
    boundary_field!("successor-head", RefRecord),
    boundary_field!("expected-generation", U64Record),
    boundary_field!("successor-generation", U64Record),
    boundary_field!("purpose", StringRecord),
    boundary_field!("policy-ref", RefRecord),
    boundary_field!("source-heads", RefSequenceRecord),
];
const WORLD_HEAD_CONFLICT_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("branch-id", StringRecord),
    boundary_field!("expected-head", RefRecord),
    boundary_field!("expected-generation", U64Record),
    boundary_field!("members", AnySequenceRecord),
    boundary_field!("conflict-ref", RefRecord),
    boundary_field!("non-claims", UniqueStringSequenceRecord),
];
const WORLD_HEAD_TRANSITION_RECEIPT_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("decision", StringRecord),
    boundary_field!("claim-ref", RefRecord),
    boundary_field!("statement-ref", RefRecord),
    boundary_field!("authentication-decision-ref", RefRecord),
    boundary_field!("authority-ref", RefRecord),
    boundary_field!("before-head", OptionalRefRecord),
    boundary_field!("before-generation", AnyRecord),
    boundary_field!("after-head", OptionalRefRecord),
    boundary_field!("after-generation", AnyRecord),
    boundary_field!("currentness", StringRecord),
    boundary_field!("issues", StringSequenceRecord),
    boundary_field!("non-claims", UniqueStringSequenceRecord),
];

pub const WORLD_HEAD_CLAIM_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-head-claim",
        version: "v1",
        record_label: WORLD_HEAD_CLAIM_RECORD,
        schema_id: molten_core::world_head::WORLD_HEAD_CLAIM_SCHEMA,
        fields: WORLD_HEAD_CLAIM_FIELDS,
    };
pub const WORLD_HEAD_CONFLICT_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-head-conflict",
        version: "v1",
        record_label: WORLD_HEAD_CONFLICT_RECORD,
        schema_id: molten_core::world_head::WORLD_HEAD_CONFLICT_SCHEMA,
        fields: WORLD_HEAD_CONFLICT_FIELDS,
    };
pub const WORLD_HEAD_TRANSITION_RECEIPT_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-head-transition-receipt",
        version: "v1",
        record_label: WORLD_HEAD_TRANSITION_RECEIPT_RECORD,
        schema_id: molten_core::world_head::WORLD_HEAD_TRANSITION_SCHEMA,
        fields: WORLD_HEAD_TRANSITION_RECEIPT_FIELDS,
    };
pub const WORLD_HEAD_BOUNDARY_SCHEMAS: [molten_preserves_shell::BoundarySchemaSpec; WORLD_HEAD_BOUNDARY_SCHEMA_COUNT] = [
    WORLD_HEAD_CLAIM_BOUNDARY_SCHEMA,
    WORLD_HEAD_CONFLICT_BOUNDARY_SCHEMA,
    WORLD_HEAD_TRANSITION_RECEIPT_BOUNDARY_SCHEMA,
];

pub const WORLD_HEAD_NON_CLAIMS: [&str; NON_CLAIM_COUNT] = [
    "authentication-does-not-grant-branch-authority",
    "generation-fencing-does-not-prove-whole-store-rollback-detection",
    "local-atomicity-does-not-prove-remote-publication",
    "local-head-state-does-not-prove-distributed-consensus",
    "conflict-retention-does-not-select-application-meaning",
    "world-head-receipts-do-not-prove-commit-correctness",
    "world-head-receipts-do-not-prove-effect-release",
    "world-head-receipts-do-not-prove-release-eligibility",
];
