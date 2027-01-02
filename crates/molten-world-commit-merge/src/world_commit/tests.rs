use super::*;

const INITIAL_REVISION: u64 = 1;
const WORLD_COMMIT_FIELD_COUNT: u64 = 6;
const WORLD_COMMIT_SCHEMA_ARTIFACT_COUNT: usize = 4;
const WORLD_COMMIT_SCHEMA_ARTIFACTS: [&str; WORLD_COMMIT_SCHEMA_ARTIFACT_COUNT] = [
    include_str!("../../../../schemas/preserves-boundaries/molten-world-commit-v1.preserves"),
    include_str!("../../../../schemas/preserves-boundaries/molten-world-commit-capture-receipt-v1.preserves"),
    include_str!("../../../../schemas/preserves-boundaries/molten-world-commit-closure-report-v1.preserves"),
    include_str!("../../../../schemas/preserves-boundaries/molten-world-commit-restore-plan-v1.preserves"),
];

fn fixture_ref(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn profile() -> molten_core::world_commit::SnapshotProfile {
    molten_core::world_commit::SnapshotProfile {
        kind: molten_core::world_commit::SnapshotProfileKind::Logical,
        profile_ref: molten_core::world_commit::SnapshotProfileRef::new(fixture_ref("world-profile"))
            .expect("profile ref"),
        cohort_ref: None,
    }
}

fn observation(kind: molten_core::world_commit::RootKind) -> molten_core::world_commit::RootObservation {
    let value = molten_preserves_shell::record("world-root-fixture-v1", vec![
        molten_preserves_shell::string(kind.as_str()),
        molten_preserves_shell::string(format!("{}-payload", kind.as_str())),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value).expect("root bytes");
    assert!(!bytes.is_empty());
    assert!(!kind.as_str().is_empty());
    molten_core::world_commit::RootObservation {
        root: molten_core::world_commit::RevisionRootRef::parse(
            kind,
            molten_preserves_shell::content_ref_from_bytes(&bytes),
        )
        .expect("typed root"),
        source_kind: kind,
        schema_validated: true,
        stability: molten_core::world_commit::ObservationStability::Mutable(
            molten_core::world_commit::RevisionFence::new(kind, format!("{}-source", kind.as_str()), INITIAL_REVISION)
                .expect("revision fence"),
        ),
        durable: false,
        inventory_complete: true,
    }
}

fn canonical_fixture() -> CanonicalRevision {
    let profile = profile();
    let request = molten_core::world_commit::RecordRequest {
        version: molten_core::world_commit::RevisionVersion::V1,
        profile: profile.clone(),
        parents: Vec::new(),
        observations: profile.kind.required_roots().iter().map(|kind| observation(*kind)).collect(),
        bounds: explicit_bounds(),
    };
    let plan = molten_core::world_commit::plan_record(&request).expect("capture plan");
    canonical_revision(&plan.core, &request.bounds).expect("canonical commit")
}

fn explicit_bounds() -> molten_core::world_commit::RevisionBounds {
    molten_core::world_commit::RevisionBounds {
        max_parents: molten_core::world_commit::MAX_WORLD_COMMIT_PARENTS,
        max_roots: molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: molten_core::world_commit::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
    }
}

#[test]
fn port_failures_exclude_sensitive_adapter_messages_from_receipt_codes() {
    // r[verify molten.world_commit.verification]
    let error = RevisionPortError::new("root-observation-failed", "secret=do-not-record");

    let issue = super::shell::port_issue(&error);

    assert_eq!(issue, "port:root-observation-failed");
    assert!(!issue.contains("do-not-record"));
}

#[test]
fn checked_schema_artifacts_match_the_rust_boundary_specs() {
    // r[verify molten.world_commit.verification]
    for (source, spec) in WORLD_COMMIT_SCHEMA_ARTIFACTS.iter().zip(WORLD_COMMIT_BOUNDARY_SCHEMAS) {
        let value = molten_preserves_shell::parse_text(source).expect("schema artifact");
        let fields = molten_preserves_shell::simple_record_fields(
            &value,
            "preserves-boundary-schema-artifact-v1",
            WORLD_COMMIT_FIELD_COUNT,
        )
        .expect("schema artifact fields");
        assert_eq!(
            molten_preserves_shell::record_string_field(&fields[0], molten_preserves_shell::RecordField {
                record: "family",
                field: "family",
            })
            .unwrap(),
            spec.family
        );
        assert_eq!(
            molten_preserves_shell::record_string_field(&fields[1], molten_preserves_shell::RecordField {
                record: "version",
                field: "version",
            })
            .unwrap(),
            spec.version
        );
        assert_eq!(
            molten_preserves_shell::record_string_field(&fields[2], molten_preserves_shell::RecordField {
                record: "preserves-schema-version",
                field: "Preserves schema version",
            })
            .unwrap(),
            preserves_schema::PRESERVES_SCHEMA_SPEC_VERSION
        );
        assert_eq!(
            molten_preserves_shell::record_string_field(&fields[3], molten_preserves_shell::RecordField {
                record: "record-label",
                field: "record label",
            })
            .unwrap(),
            spec.record_label
        );
        assert_eq!(
            molten_preserves_shell::record_string_field(&fields[4], molten_preserves_shell::RecordField {
                record: "schema-id",
                field: "schema id",
            })
            .unwrap(),
            spec.schema_id
        );
    }
}

#[test]
fn versioned_boundary_schemas_have_distinct_canonical_identities() {
    // r[verify molten.world_commit.verification]
    let refs = WORLD_COMMIT_BOUNDARY_SCHEMAS
        .iter()
        .map(molten_preserves_shell::boundary_schema_ref)
        .collect::<molten_node_host::error::Result<Vec<_>>>()
        .expect("world commit schema refs");
    let unique = refs.iter().map(|reference| reference.as_str()).collect::<std::collections::BTreeSet<_>>();

    assert_eq!(refs.len(), WORLD_COMMIT_BOUNDARY_SCHEMAS.len());
    assert_eq!(unique.len(), refs.len());
    assert!(WORLD_COMMIT_BOUNDARY_SCHEMAS.iter().all(|schema| schema.version == "v1"));
}

#[test]
fn canonical_codec_roundtrips_fixture_and_binds_every_behavior_input() {
    // r[verify molten.world_commit.core]
    let first = canonical_fixture();
    let fixture = molten_preserves_shell::parse_text(include_str!(
        "../../../../tests/fixtures/world-commit/logical-v1.preserves"
    ))
    .expect("logical fixture");
    let fixture_bytes = molten_preserves_shell::canonical_bytes(&fixture).expect("logical fixture bytes");
    assert_eq!(fixture_bytes, first.bytes);
    let parsed = parse_canonical_revision_with_ref(&first.bytes, &first.commit_ref, &explicit_bounds())
        .expect("roundtrip world commit");
    assert_eq!(parsed, first);

    let mut changed = first.core.clone();
    let replacement = molten_core::world_commit::RevisionRootRef::parse(
        molten_core::world_commit::RootKind::Artifact,
        fixture_ref("changed-artifact-root"),
    )
    .expect("changed artifact root");
    changed.roots.retain(|root| root.kind() != molten_core::world_commit::RootKind::Artifact);
    changed.roots.push(replacement);
    let changed = canonical_revision(&changed, &explicit_bounds()).expect("changed commit");
    assert_ne!(changed.commit_ref, first.commit_ref);
}

#[test]
fn codec_rejects_stale_schema_embedded_evidence_and_non_normalized_roots() {
    // r[verify molten.world_commit.verification]
    assert!(parse_canonical_revision(b"malformed-packed-preserves", &explicit_bounds()).is_err());
    let canonical = canonical_fixture();
    let fields = preserves::ValueImpl::collect_simple_record(
        &canonical.value,
        WORLD_COMMIT_RECORD,
        Some(usize::try_from(WORLD_COMMIT_FIELD_COUNT).expect("world commit field count fits usize")),
    )
    .expect("world commit fields");

    let mut stale = fields.fields_iter().map(molten_preserves_shell::value_to_iovalue).collect::<Vec<_>>();
    stale[0] = molten_preserves_shell::string("molten.world-commit.v2");
    let stale_bytes =
        molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record(WORLD_COMMIT_RECORD, stale))
            .expect("stale bytes");
    assert!(parse_canonical_revision(&stale_bytes, &explicit_bounds()).is_err());

    let mut embedded = fields.fields_iter().map(molten_preserves_shell::value_to_iovalue).collect::<Vec<_>>();
    embedded.push(molten_preserves_shell::record("attestation", vec![molten_preserves_shell::string(fixture_ref(
        "forbidden-attestation",
    ))]));
    let embedded_bytes =
        molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record(WORLD_COMMIT_RECORD, embedded))
            .expect("embedded evidence bytes");
    assert!(parse_canonical_revision(&embedded_bytes, &explicit_bounds()).is_err());

    let mut reordered = canonical.core.clone();
    reordered.roots.reverse();
    let reordered_bytes =
        molten_preserves_shell::canonical_bytes(&revision_value(&reordered)).expect("reordered bytes");
    assert!(parse_canonical_revision(&reordered_bytes, &explicit_bounds()).is_err());
}

#[test]
fn detached_valence_and_artifact_auth_projections_leave_revision_identity_unchanged() {
    // r[verify molten.world_commit.detached_evidence]
    let commit = canonical_fixture();
    let identity_before = commit.commit_ref.clone();
    let valence = project_revision_to_valence(&commit).expect("Valence projection");
    let statement = project_revision_artifact_auth_statement(&commit, RevisionArtifactAuthInput {
        producer_id: "molten",
        key_id: "world-commit-evidence-key",
        key_identity_ref: &fixture_ref("public-key"),
        verifier_context_ref: &fixture_ref("verifier-context"),
    })
    .expect("artifact-auth statement");
    artifact_auth_core::canonical_statement_bytes(&statement).expect("canonical artifact-auth statement");

    assert!(valence.report.valid);
    assert_eq!(commit.commit_ref, identity_before);
    assert_eq!(
        statement.scope.subject.digest_hex,
        molten_preserves_shell::content_ref_hex(commit.commit_ref.as_str()).expect("commit digest")
    );
}

#[test]
fn closure_report_receipt_identity_uses_typed_issue_codes_not_debug_output() {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    let commit = canonical_fixture();
    let report = molten_core::world_commit::ClosureReport {
        commit_ref: commit.commit_ref.clone(),
        complete: false,
        first_missing_root: Some(molten_core::world_commit::RootKind::Policy),
        issues: vec![
            molten_core::world_commit::ClosureError::InvalidCore(molten_core::world_commit::RecordError::ZeroBound(
                "max-closure-objects",
            )),
            molten_core::world_commit::ClosureError::MissingRootObject(molten_core::world_commit::RootKind::Policy),
        ],
    };
    let canonical = canonical_closure_report(&commit.commit_ref, &report).expect("closure report");
    let text = molten_preserves_shell::to_text(&canonical.value).expect("closure report text");
    assert!(text.contains("\"invalid-core:zero-bound:max-closure-objects\""));
    assert!(text.contains("\"missing-root-object:policy\""));
    assert!(!text.contains("ZeroBound"), "Debug output is not receipt data");
    assert!(!text.contains("MissingRootObject"), "Debug output is not receipt data");
    assert_eq!(canonical.report_ref, molten_preserves_shell::content_ref_from_bytes(&canonical.bytes));
    assert_eq!(
        canonical_closure_report(&commit.commit_ref, &report).expect("repeat").report_ref,
        canonical.report_ref
    );
}
