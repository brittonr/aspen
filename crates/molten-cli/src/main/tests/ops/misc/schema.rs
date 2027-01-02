use crate::tests::*;

#[test]
fn schema_identity_commands_work() {
    let dir = temp_dir("schema-cli");
    let files = schema_files(&dir);
    write_file(&files.shape, schema_shape()).expect("write shape");
    let refs = run_schema_identities(&dir, &files);
    run_schema_alias_and_compat(&dir, &files, &refs);
    run_schema_fingerprint_search(&dir.join("registry"), schema_shape());
}

struct SchemaFiles {
    shape: PathBuf,
    expected_identity: PathBuf,
    actual_identity: PathBuf,
    alias: PathBuf,
    compat: PathBuf,
}

struct SchemaRefs {
    expected: String,
    actual: String,
}

fn schema_shape() -> &'static str {
    r#"<shape "record" "profile" [<shape "field" "name" <shape "string">> <shape "field" "age" <shape "u64">>]>"#
}

fn schema_files(dir: &Path) -> SchemaFiles {
    SchemaFiles {
        shape: dir.join("shape.preserves"),
        expected_identity: dir.join("expected-identity.preserves"),
        actual_identity: dir.join("actual-identity.preserves"),
        alias: dir.join("alias.preserves"),
        compat: dir.join("compat.preserves"),
    }
}

fn run_schema_identities(dir: &Path, files: &SchemaFiles) -> SchemaRefs {
    let expected = test_ref("expected-schema-cli");
    let actual = test_ref("actual-schema-cli");
    crate::cli_schema::run(crate::cli_schema::Command::Identity {
        shape: files.shape.clone(),
        schema_ref: expected.clone(),
        mode: "structural".to_string(),
        brand_ref: None,
        out: files.expected_identity.clone(),
        receipt_out: Some(dir.join("expected-identity-receipt.preserves")),
    })
    .expect("schema expected identity");
    crate::cli_schema::run(crate::cli_schema::Command::Identity {
        shape: files.shape.clone(),
        schema_ref: actual.clone(),
        mode: "structural".to_string(),
        brand_ref: None,
        out: files.actual_identity.clone(),
        receipt_out: Some(dir.join("actual-identity-receipt.preserves")),
    })
    .expect("schema actual identity");
    assert!(files.expected_identity.exists());
    assert!(files.actual_identity.exists());
    SchemaRefs { expected, actual }
}

fn run_schema_alias_and_compat(dir: &Path, files: &SchemaFiles, refs: &SchemaRefs) {
    crate::cli_schema::run(crate::cli_schema::Command::Alias {
        from_ref: refs.actual.clone(),
        to_ref: refs.expected.clone(),
        scope: "storage".to_string(),
        out: files.alias.clone(),
        receipt_out: Some(dir.join("alias-receipt.preserves")),
    })
    .expect("schema alias");
    assert!(files.alias.exists());
    crate::cli_schema::run(crate::cli_schema::Command::Compat {
        expected_identity: files.expected_identity.clone(),
        actual_identity: files.actual_identity.clone(),
        alias: Some(files.alias.clone()),
        migration_ref: None,
        out: Some(files.compat.clone()),
        receipt_out: Some(dir.join("compat-receipt.preserves")),
    })
    .expect("schema compat");
    assert!(fs::read_to_string(&files.compat).expect("read compat").contains("schema-compatibility-v1"));
}

fn run_schema_fingerprint_search(registry: &Path, shape: &str) {
    let schema_artifact = molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "schema".to_string(),
        payload: record("schema-source", vec![string("cli")]),
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        installer_ref: test_ref("installer"),
        capability_refs: vec![test_ref("capability")],
    })
    .expect("install schema artifact");
    let identity_value = molten::descriptor::identity_value(&molten::descriptor::IdentityInput {
        mode: "structural".to_string(),
        schema_ref: schema_artifact.artifact_ref.clone(),
        shape: parse_text(shape).expect("parse shape"),
        brand_ref: None,
        metadata_refs: vec![test_ref("metadata")],
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
    })
    .expect("identity value");
    let identity = molten::descriptor::parse_identity(&identity_value).expect("parse identity");
    assert!(!schema_artifact.artifact_ref.is_empty());
    assert!(!identity.structural_fingerprint.is_empty());
    molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "schema-identity".to_string(),
        payload: identity_value,
        schema_refs: vec![schema_artifact.artifact_ref.clone()],
        dependency_refs: vec![schema_artifact.artifact_ref],
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        installer_ref: test_ref("installer"),
        capability_refs: vec![test_ref("capability")],
    })
    .expect("install schema identity artifact");
    crate::cli_schema::run(crate::cli_schema::Command::SearchFingerprint {
        registry: registry.to_path_buf(),
        fingerprint: identity.structural_fingerprint,
    })
    .expect("schema search fingerprint");
}
