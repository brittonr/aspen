use preserves::ValueImpl;

const WORLD_COMMIT_RECORD_ARITY: u64 = 6;
const PROFILE_RECORD_ARITY: u64 = 3;
const TYPED_ROOT_RECORD_ARITY: u64 = 2;

// r[impl molten.world_commit.core]
// r[impl molten.world_commit.verification]
pub fn parse_canonical_revision(
    bytes: &[u8],
    bounds: &molten_core::world_commit::RevisionBounds,
) -> molten_node_host::error::Result<super::CanonicalRevision> {
    let decoded = molten_preserves_shell::strict_canonical_decode(bytes)?;
    let fields = molten_preserves_shell::simple_record_fields(
        &decoded.value,
        super::WORLD_COMMIT_RECORD,
        WORLD_COMMIT_RECORD_ARITY,
    )?;
    let schema = molten_preserves_shell::required_string_field(&fields[0], "world commit schema")?;
    if schema != molten_core::world_commit::WORLD_COMMIT_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world commit schema {schema} is not supported"
        )));
    }
    let core = molten_core::world_commit::RevisionBase {
        version: parse_version(&fields[1])?,
        profile: parse_profile(&fields[2])?,
        parents: parse_parents(&fields[3], bounds.max_parents)?,
        roots: parse_roots(&fields[4], bounds.max_roots)?,
        completeness: parse_completeness(&fields[5], bounds.max_roots)?,
    };
    let canonical = super::canonical_revision(&core, bounds)?;
    if canonical.bytes != bytes {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit input is canonical Preserves but not normalized world-commit order",
        ));
    }
    debug_assert_eq!(canonical.bytes, bytes);
    debug_assert_eq!(schema, molten_core::world_commit::WORLD_COMMIT_SCHEMA);
    Ok(canonical)
}

pub fn parse_canonical_revision_with_ref(
    bytes: &[u8],
    expected_ref: &molten_core::world_commit::WorldCommitRef,
    bounds: &molten_core::world_commit::RevisionBounds,
) -> molten_node_host::error::Result<super::CanonicalRevision> {
    let canonical = parse_canonical_revision(bytes, bounds)?;
    if canonical.commit_ref != *expected_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world commit identity mismatch: expected {expected_ref}, got {}",
            canonical.commit_ref
        )));
    }
    Ok(canonical)
}

fn parse_version(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<molten_core::world_commit::RevisionVersion> {
    let fields = wrapped_fields(value, "version", 1)?;
    let version = molten_preserves_shell::required_string_field(&fields[0], "world commit version")?;
    molten_core::world_commit::RevisionVersion::parse(&version).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness(format!("unsupported world commit version {version}"))
    })
}

fn parse_profile(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<molten_core::world_commit::SnapshotProfile> {
    let fields = wrapped_fields(value, "profile", PROFILE_RECORD_ARITY)?;
    let kind_text = molten_preserves_shell::required_string_field(&fields[0], "snapshot profile kind")?;
    let kind = molten_core::world_commit::SnapshotProfileKind::parse(&kind_text).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness(format!("unsupported snapshot profile kind {kind_text}"))
    })?;
    let profile_ref = molten_preserves_shell::required_content_ref_string(&fields[1], "snapshot profile ref")?;
    let cohort_ref = parse_optional_ref(&fields[2], "snapshot cohort ref")?
        .map(molten_core::world_commit::SnapshotCohortRef::new)
        .transpose()
        .map_err(|issue| {
            molten_node_host::error::Failure::invalid_harness(format!("invalid snapshot cohort ref: {issue:?}"))
        })?;
    let profile_ref = molten_core::world_commit::SnapshotProfileRef::new(profile_ref).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid snapshot profile ref: {issue:?}"))
    })?;
    debug_assert!(!kind_text.is_empty());
    debug_assert!(!profile_ref.as_str().is_empty());
    Ok(molten_core::world_commit::SnapshotProfile {
        kind,
        profile_ref,
        cohort_ref,
    })
}

fn parse_parents(
    value: &preserves::Value<preserves::IOValue>,
    maximum: usize,
) -> molten_node_host::error::Result<Vec<molten_core::world_commit::WorldCommitRef>> {
    let values = wrapped_sequence(value, "parents", maximum)?;
    values
        .as_slice()
        .iter()
        .map(|value| {
            let reference = molten_preserves_shell::required_content_ref_string(value, "world commit parent")?;
            molten_core::world_commit::WorldCommitRef::new(reference).map_err(|issue| {
                molten_node_host::error::Failure::invalid_harness(format!("invalid world commit parent: {issue:?}"))
            })
        })
        .collect()
}

fn parse_roots(
    value: &preserves::Value<preserves::IOValue>,
    maximum: usize,
) -> molten_node_host::error::Result<Vec<molten_core::world_commit::RevisionRootRef>> {
    let values = wrapped_sequence(value, "roots", maximum)?;
    values.as_slice().iter().map(parse_root).collect()
}

fn parse_root(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<molten_core::world_commit::RevisionRootRef> {
    let fields = wrapped_fields(value, "typed-root", TYPED_ROOT_RECORD_ARITY)?;
    let kind_text = molten_preserves_shell::required_string_field(&fields[0], "world root kind")?;
    let kind = molten_core::world_commit::RootKind::parse(&kind_text).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness(format!("unsupported world root kind {kind_text}"))
    })?;
    let reference = molten_preserves_shell::required_content_ref_string(&fields[1], "world root ref")?;
    molten_core::world_commit::RevisionRootRef::parse(kind, reference).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid {} root ref: {issue:?}", kind.as_str()))
    })
}

fn parse_completeness(
    value: &preserves::Value<preserves::IOValue>,
    maximum: usize,
) -> molten_node_host::error::Result<molten_core::world_commit::CompletenessClaim> {
    let values = wrapped_sequence(value, "completeness", maximum)?;
    let mut required_roots = Vec::with_capacity(values.len());
    for value in values.as_slice() {
        let kind_text = molten_preserves_shell::required_string_field(value, "completeness root kind")?;
        required_roots.push(molten_core::world_commit::RootKind::parse(&kind_text).map_err(|_| {
            molten_node_host::error::Failure::invalid_harness(format!("unsupported completeness root kind {kind_text}"))
        })?);
    }
    Ok(molten_core::world_commit::CompletenessClaim { required_roots })
}

fn parse_optional_ref(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> molten_node_host::error::Result<Option<String>> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let fields = value.collect_simple_record("some", Some(1)).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness(format!("expected <none> or <some ref> for {field}"))
    })?;
    molten_preserves_shell::required_content_ref_string(&fields[0], field).map(Some)
}

fn wrapped_fields(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    arity: u64,
) -> molten_node_host::error::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = molten_preserves_shell::simple_record_fields(&value, label, arity)?;
    Ok(fields.fields_iter().cloned().collect())
}

fn wrapped_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    maximum: usize,
) -> molten_node_host::error::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let fields = wrapped_fields(value, label, 1)?;
    let values = molten_preserves_shell::required_sequence_field(&fields[0], label)?;
    if values.len() > maximum {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world commit {label} count {} exceeds maximum {maximum}",
            values.len()
        )));
    }
    Ok(values.into_owned())
}

const WORLD_COMMIT_BOUNDARY_SCHEMA_COUNT: usize = 4;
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

const WORLD_COMMIT_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("version", AnyRecord),
    boundary_field!("profile", AnyRecord),
    boundary_field!("parents", AnySequenceRecord),
    boundary_field!("roots", AnySequenceRecord),
    boundary_field!("completeness", AnySequenceRecord),
];
const CAPTURE_RECEIPT_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("decision", StringRecord),
    boundary_field!("commit-ref", OptionalRefRecord),
    boundary_field!("profile-ref", RefRecord),
    boundary_field!("persisted-roots", AnySequenceRecord),
    boundary_field!("revision-fences", AnySequenceRecord),
    boundary_field!("publication", StringRecord),
    boundary_field!("issues", StringSequenceRecord),
    boundary_field!("non-claims", UniqueStringSequenceRecord),
];
const CLOSURE_REPORT_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("commit-ref", RefRecord),
    boundary_field!("decision", StringRecord),
    boundary_field!("first-missing-root", AnyRecord),
    boundary_field!("issues", StringSequenceRecord),
    boundary_field!("non-claims", UniqueStringSequenceRecord),
];
const RESTORE_PLAN_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("commit-ref", RefRecord),
    boundary_field!("steps", AnySequenceRecord),
    boundary_field!("replay", AnySequenceRecord),
    boundary_field!("current-admission-required", AnyRecord),
    boundary_field!("non-claims", UniqueStringSequenceRecord),
];

pub const WORLD_COMMIT_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-commit",
        version: "v1",
        record_label: super::WORLD_COMMIT_RECORD,
        schema_id: molten_core::world_commit::WORLD_COMMIT_SCHEMA,
        fields: WORLD_COMMIT_FIELDS,
    };
pub const WORLD_COMMIT_CAPTURE_RECEIPT_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-commit-capture-receipt",
        version: "v1",
        record_label: super::WORLD_COMMIT_CAPTURE_RECEIPT_RECORD,
        schema_id: molten_core::world_commit::WORLD_COMMIT_CAPTURE_RECEIPT_SCHEMA,
        fields: CAPTURE_RECEIPT_FIELDS,
    };
pub const WORLD_COMMIT_CLOSURE_REPORT_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-commit-closure-report",
        version: "v1",
        record_label: super::WORLD_COMMIT_CLOSURE_REPORT_RECORD,
        schema_id: molten_core::world_commit::WORLD_COMMIT_CLOSURE_REPORT_SCHEMA,
        fields: CLOSURE_REPORT_FIELDS,
    };
pub const WORLD_COMMIT_RESTORE_PLAN_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-commit-restore-plan",
        version: "v1",
        record_label: super::WORLD_COMMIT_RESTORE_PLAN_RECORD,
        schema_id: molten_core::world_commit::WORLD_COMMIT_RESTORE_PLAN_SCHEMA,
        fields: RESTORE_PLAN_FIELDS,
    };

pub const WORLD_COMMIT_BOUNDARY_SCHEMAS: [molten_preserves_shell::BoundarySchemaSpec;
    WORLD_COMMIT_BOUNDARY_SCHEMA_COUNT] = [
    WORLD_COMMIT_BOUNDARY_SCHEMA,
    WORLD_COMMIT_CAPTURE_RECEIPT_BOUNDARY_SCHEMA,
    WORLD_COMMIT_CLOSURE_REPORT_BOUNDARY_SCHEMA,
    WORLD_COMMIT_RESTORE_PLAN_BOUNDARY_SCHEMA,
];
