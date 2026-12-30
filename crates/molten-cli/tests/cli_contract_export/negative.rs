fn run_contract_check_failure(
    dir: &std::path::Path,
    filename: &str,
    doc: &serde_json::Value,
) -> Result<String, String> {
    let path = dir.join(filename);
    let encoded = serde_json::to_vec_pretty(doc).map_err(|err| format!("json encode: {err}"))?;
    std::fs::write(&path, encoded).map_err(|err| format!("write {filename}: {err}"))?;
    let out = std::process::Command::new(crate::molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(&path)
        .output()
        .map_err(|err| format!("check contract drift: {err}"))?;
    assert!(!out.status.success(), "{filename} must fail contract check closed");
    Ok(String::from_utf8_lossy(&out.stderr).into_owned())
}

fn assert_cli_surface_drift_cases(dir: &std::path::Path, baseline: &serde_json::Value) -> Result<(), String> {
    let mut flag_drift = baseline.clone();
    let gc_args = flag_drift["payload"]["binaries"]["molten"]["subcommands"]["mantle-coord"]["subcommands"]
        ["gc-plan-check"]["args"]
        .as_object_mut()
        .ok_or("gc-plan-check args")?;
    let moved = gc_args.remove("--plan-digest").ok_or("remove --plan-digest")?;
    gc_args.insert(String::from("--plan-hash-renamed"), moved);
    let flag_err = run_contract_check_failure(dir, "flag-drift.json", &flag_drift)?;
    assert!(flag_err.contains("mantle-coord gc-plan-check"), "expected subcommand diff: {flag_err}");
    assert!(flag_err.contains("--plan-digest"), "expected flag diff: {flag_err}");

    let mut subcmd_drift = baseline.clone();
    subcmd_drift["payload"]["binaries"]["molten"]["subcommands"]["rising-tide"]["subcommands"]
        .as_object_mut()
        .ok_or("rising-tide subcommands")?
        .remove("promote-check")
        .ok_or("remove promote-check")?;
    let subcmd_err = run_contract_check_failure(dir, "subcmd-drift.json", &subcmd_drift)?;
    assert!(subcmd_err.contains("rising-tide promote-check"), "expected exact subcommand diff: {subcmd_err}");
    Ok(())
}

// r[verify molten.contracts.locked_cli_and_json_export]
#[test]
fn contract_check_fails_closed_on_flag_subcommand_schema_and_digest_drift() {
    let dir = tempfile::tempdir().expect("tempdir");
    let baseline: serde_json::Value = serde_json::from_slice(
        &std::fs::read(crate::locked_contract_path().expect("checked-in contract path"))
            .expect("read checked-in contract"),
    )
    .expect("parse baseline");

    assert_cli_surface_drift_cases(dir.path(), &baseline).expect("surface drift cases");

    let mut schema_drift = baseline.clone();
    schema_drift["payload"]["surfaces"]["source-gate-trust"]["envelope_schemas"]["mantle_trust"]["schema_id"] =
        serde_json::Value::String(String::from("mutated-trust-schema-v99"));
    let schema_err = run_contract_check_failure(dir.path(), "schema-drift.json", &schema_drift).expect("schema drift");
    assert!(schema_err.contains("source-gate-trust.envelope_schemas.mantle_trust"));

    let mut digest_drift = baseline;
    let upper = digest_drift["contract_blake3"].as_str().expect("digest").to_ascii_uppercase();
    digest_drift["contract_blake3"] = serde_json::Value::String(upper);
    let digest_err = run_contract_check_failure(dir.path(), "digest-drift.json", &digest_drift).expect("digest drift");
    assert!(digest_err.contains("non-canonical digest"));

    let missing_out = std::process::Command::new(crate::molten_bin())
        .args(["contract", "export", "--format", "json", "--check", "--path"])
        .arg(dir.path().join("missing-contract.json"))
        .output()
        .expect("check missing contract");
    assert!(!missing_out.status.success(), "missing contract file must fail closed");
}
