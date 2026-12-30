// r[verify molten.spacewasm_core.materialization]
#[test]
fn local_integrity_cannot_replace_published_identity() {
    let tool = super::Tool {
        path: "/nix/store/local/tool".into(),
        blake3: "1".repeat(64),
    };
    let trust = super::Trust {
        mantle: tool.clone(),
        octet: tool.clone(),
        chaos: tool,
        bundle_identity: String::new(),
        octet_profile_identity: "2".repeat(64),
        cohort_identity: "3".repeat(64),
        probe_blake3: "4".repeat(64),
    };
    assert_eq!(super::validate_pins(&trust), Err("missing authority-pinned external identity".into()));
}

#[test]
fn authority_pins_reject_uppercase_digest_hex() {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    let tool = super::Tool {
        path: "/nix/store/local/tool".into(),
        blake3: "1".repeat(64),
    };
    let mut trust = super::Trust {
        mantle: tool.clone(),
        octet: tool.clone(),
        chaos: tool,
        bundle_identity: format!("blake3:{}", "a".repeat(64)),
        octet_profile_identity: format!("b3:{}", "b".repeat(64)),
        cohort_identity: "c".repeat(64),
        probe_blake3: "d".repeat(64),
    };
    assert_eq!(super::validate_pins(&trust), Ok(()));
    trust.bundle_identity = format!("blake3:{}", "A".repeat(64));
    assert_eq!(super::validate_pins(&trust), Err("missing authority-pinned external identity".into()));
    trust.bundle_identity = format!("blake3:{}", "a".repeat(64));
    trust.probe_blake3 = format!("{}F", "d".repeat(63));
    assert_eq!(super::validate_pins(&trust), Err("missing authority-pinned external identity".into()));
}

#[test]
fn valid_hostless_member_cannot_stand_for_named_abi_fixture() {
    let manifest = serde_json::json!({"members":[{
        "path":"fixtures/wasm/hostless41.wasm", "digest_blake3":"same-bytes-digest"
    }]});
    assert!(super::checks::require_bundle_member(&manifest, "same-bytes-digest").is_err());
}

#[test]
fn distinguishes_completed_output_guest_failure_and_unknown_traps() {
    assert!(super::checks::validate_row(&serde_json::json!({"outcome":"unsupported"})).is_err());
    let mut row = serde_json::json!({"outcome":"completed", "trap_class":null, "output_hex":"",
        "hostcalls":[], "globals":[], "memory_blake3":"observed-memory"});
    assert!(super::checks::validate_row(&row).is_err());
    row["outcome"] = serde_json::json!("invalid-output");
    assert!(super::checks::validate_row(&row).is_ok());
    row["outcome"] = serde_json::json!("trap");
    row["trap_class"] = serde_json::json!("generic");
    assert!(super::checks::validate_row(&row).is_err());
}

#[test]
fn stale_static_artifact_or_error_finding_cannot_be_admitted() {
    let tool = super::Tool {
        path: "/nix/store/local/tool".into(),
        blake3: "1".repeat(64),
    };
    let trust = super::Trust {
        mantle: tool.clone(),
        octet: tool.clone(),
        chaos: tool,
        bundle_identity: "2".repeat(64),
        octet_profile_identity: "3".repeat(64),
        cohort_identity: "4".repeat(64),
        probe_blake3: "5".repeat(64),
    };
    let mut report = serde_json::json!({"schema_version":"octet-evidence-rail-receipt/v1", "status":"passed",
        "rail_id":"wasm-artifact", "wasm_artifact":{"profile_id":"spacewasm-molten-abi-pilot",
        "profile_identity":trust.octet_profile_identity, "exact_artifact_identity":"b3:stale", "findings":[],
        "target_runtime":{"source_revision":super::super::profile::REVISION,
        "cohort_identity":"b3:7c537eef7bff66d0a90508715de08de79c9aaac23352e1007a6d47e7fb4674a2"}}});
    assert!(super::checks::verify_octet(&report, &trust, "actual").is_err());
    report["wasm_artifact"]["exact_artifact_identity"] = serde_json::json!("b3:actual");
    report["wasm_artifact"]["findings"] = serde_json::json!([{"severity":"error"}]);
    assert!(super::checks::verify_octet(&report, &trust, "actual").is_err());
}

#[test]
fn octet_receipt_binds_the_collector_v1_field_names() {
    let tool = super::Tool {
        path: "/nix/store/local/tool".into(),
        blake3: "1".repeat(64),
    };
    let trust = super::Trust {
        mantle: tool.clone(),
        octet: tool.clone(),
        chaos: tool,
        bundle_identity: "2".repeat(64),
        octet_profile_identity: "3".repeat(64),
        cohort_identity: "4".repeat(64),
        probe_blake3: "5".repeat(64),
    };
    // The shape `cargo octet evidence collect --rail wasm-artifact` writes at Octet 3ddd21ef.
    let receipt = serde_json::json!({"schema_version":"octet-evidence-rail-receipt/v1", "status":"passed",
        "rail_id":"wasm-artifact", "wasm_artifact":{"profile_id":"spacewasm-molten-abi-pilot",
        "profile_identity":trust.octet_profile_identity, "exact_artifact_identity":"b3:actual", "findings":[],
        "target_runtime":{"source_revision":super::super::profile::REVISION,
        "cohort_identity":"b3:7c537eef7bff66d0a90508715de08de79c9aaac23352e1007a6d47e7fb4674a2"}}});
    assert_eq!(super::checks::verify_octet(&receipt, &trust, "actual"), Ok(()));
    // A receipt carrying only the pre-v1 `/schema` and `/rail` names is not an Octet v1 receipt.
    let mut legacy = receipt.clone();
    let fields = legacy.as_object_mut().unwrap();
    let schema = fields.remove("schema_version").unwrap();
    let rail = fields.remove("rail_id").unwrap();
    fields.insert("schema".into(), schema);
    fields.insert("rail".into(), rail);
    assert!(super::checks::verify_octet(&legacy, &trust, "actual").is_err());
    let mut other_rail = receipt;
    other_rail["rail_id"] = serde_json::json!("wasm-component");
    assert!(super::checks::verify_octet(&other_rail, &trust, "actual").is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn directory_handoff_is_the_open_directory_not_a_symlink() {
    let temporary = tempfile::tempdir().unwrap();
    let directory = cap_std::fs::Dir::open_ambient_dir(temporary.path(), cap_std::ambient_authority()).unwrap();
    directory.write("manifest.json", b"{}").unwrap();
    let link = super::io::command_path(&directory).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    // Verifiers that refuse symlinked roots (Mantle's no-follow bundle check) see the directory itself.
    let handoff = super::io::directory_path(&directory).unwrap();
    let metadata = std::fs::symlink_metadata(&handoff).unwrap();
    assert!(metadata.is_dir());
    assert!(!metadata.file_type().is_symlink());
    assert_eq!(std::fs::read(handoff.join("manifest.json")).unwrap(), b"{}");
}

#[cfg(target_os = "linux")]
#[test]
fn directory_handoff_ignores_a_directory_substituted_at_the_source_path() {
    let temporary = tempfile::tempdir().unwrap();
    let source = temporary.path().join("bundle");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("manifest.json"), b"opened").unwrap();
    let directory = cap_std::fs::Dir::open_ambient_dir(&source, cap_std::ambient_authority()).unwrap();
    let handoff = super::io::directory_path(&directory).unwrap();
    std::fs::rename(&source, temporary.path().join("moved")).unwrap();
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("manifest.json"), b"substituted").unwrap();
    // The verifier reads the directory that was opened, never whatever now occupies its path.
    assert_eq!(std::fs::read(handoff.join("manifest.json")).unwrap(), b"opened");
    assert_ne!(std::fs::canonicalize(&handoff).unwrap(), std::fs::canonicalize(&source).unwrap());
}
