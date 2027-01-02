pub(super) fn require_bundle_member(manifest: &serde_json::Value, digest: &str) -> Result<String, String> {
    let members = manifest.get("members").and_then(serde_json::Value::as_array).ok_or("bundle members missing")?;
    let member = members
        .iter()
        .find(|member| {
            member.get("digest_blake3").and_then(serde_json::Value::as_str) == Some(digest)
                && member
                    .get("path")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|path| path.starts_with("fixtures/wasm/molten-abi-"))
        })
        .ok_or("candidate is not an exact named ABI fixture bundle member")?;
    let path = member.get("path").and_then(serde_json::Value::as_str).ok_or("fixture path missing")?;
    let name = path
        .strip_prefix("fixtures/wasm/")
        .and_then(|name| name.strip_suffix(".wasm"))
        .filter(|name| !name.contains('/'))
        .ok_or("invalid fixture member path")?;
    if !matches!(
        name,
        "molten-abi-roundtrip"
            | "molten-abi-hostcall"
            | "molten-abi-invalid-pointer"
            | "molten-abi-invalid-output"
            | "molten-abi-memory-limit"
            | "molten-abi-stack-limit"
            | "molten-abi-trap"
            | "molten-abi-out-of-fuel"
    ) {
        return Err("unknown named ABI fixture".into());
    }
    debug_assert!(name.starts_with("molten-abi-"));
    debug_assert!(!name.contains('/'));
    Ok(name.into())
}

pub(super) fn verify_octet(report: &serde_json::Value, trust: &super::Trust, digest: &str) -> Result<(), String> {
    for (path, expected) in [
        ("/schema_version", crate::profile::OCTET_RECEIPT_SCHEMA),
        ("/status", "passed"),
        ("/rail_id", "wasm-artifact"),
        ("/wasm_artifact/profile_id", crate::profile::OCTET_PROFILE),
        ("/wasm_artifact/profile_identity", trust.octet_profile_identity.as_str()),
        ("/wasm_artifact/target_runtime/source_revision", crate::profile::REVISION),
        ("/wasm_artifact/target_runtime/cohort_identity", crate::profile::OCTET_RUNTIME_COHORT),
    ] {
        equal(report, molten_preserves_shell::FieldLabel(path), expected)?;
    }
    equal(
        report,
        molten_preserves_shell::FieldLabel("/wasm_artifact/exact_artifact_identity"),
        &format!("b3:{digest}"),
    )?;
    let findings = report
        .pointer("/wasm_artifact/findings")
        .and_then(serde_json::Value::as_array)
        .ok_or("Octet findings missing")?;
    if findings
        .iter()
        .any(|finding| finding.get("severity").and_then(serde_json::Value::as_str) == Some("error"))
    {
        return Err("Octet static profile has error findings".into());
    }
    debug_assert!(!digest.is_empty());
    debug_assert!(report.pointer("/status").and_then(serde_json::Value::as_str) == Some("passed"));
    Ok(())
}

pub(super) struct ChaosDigests<'a> {
    pub(super) module_digest: &'a str,
    pub(super) input_digest: &'a str,
}

pub(super) fn verify_chaos(
    report: &serde_json::Value,
    trust: &super::Trust,
    digests: ChaosDigests<'_>,
) -> Result<(), String> {
    for (path, expected) in [
        ("/schema", crate::profile::CHAOS_DIFFERENTIAL_SCHEMA),
        ("/evidence_class", "full-molten-abi-runtime-agreement"),
        ("/source_archive_blake3", "0db57636fb83a8c47f0c55601236cab648dd5edfdd2567cae0619aa74b8c4da3"),
        ("/profile", crate::profile::OCTET_PROFILE),
        ("/wasm_feature_profile", crate::profile::MODULE_FEATURES),
        ("/verdict", "match"),
        ("/spacewasm_revision", crate::profile::REVISION),
        ("/wasmtime_version", crate::profile::REFERENCE_ENGINE_VERSION),
        ("/module_blake3", digests.module_digest),
        ("/input_blake3", digests.input_digest),
        ("/probe_blake3", trust.probe_blake3.as_str()),
    ] {
        equal(report, molten_preserves_shell::FieldLabel(path), expected)?;
    }
    let bounds = serde_json::json!({"module_bytes":65536,"input_bytes":64512,"report_bytes":1048576,
        "process_seconds":30,"reference_fuel":100000,"segment_fuel":1,"uninterrupted_slice_fuel":1000,
        "memory_bytes":65536,"hostcalls":64,"reference_stack_bytes":65536,"segments":100008});
    if report.get("bounds") != Some(&bounds) {
        return Err("differential resource cohort mismatch".into());
    }
    let reference = report.get("reference").ok_or("differential reference row missing")?;
    validate_row(reference)?;
    for mode in ["uninterrupted", "segmented", "streamed"] {
        let path = format!("/interpreter/{mode}/row");
        if report.pointer(&path) != Some(reference) {
            return Err("differential normalized row mismatch".into());
        }
    }
    debug_assert_eq!(report.get("bounds"), Some(&bounds));
    debug_assert!(!digests.module_digest.is_empty());
    Ok(())
}

pub(super) fn validate_row(row: &serde_json::Value) -> Result<(), String> {
    let outcome = row.get("outcome").and_then(serde_json::Value::as_str).ok_or("missing normalized outcome")?;
    if !matches!(
        outcome,
        "completed"
            | "invalid-input-pointer"
            | "invalid-output-pointer"
            | "memory-limit"
            | "stack-limit"
            | "fuel-exhausted"
            | "trap"
            | "invalid-output"
    ) {
        return Err("unsupported differential outcome".into());
    }
    let trap = row.get("trap_class").ok_or("missing normalized trap class")?;
    if outcome == "trap" {
        if !matches!(
            trap.as_str(),
            Some(
                "unreachable"
                    | "divide-by-zero"
                    | "integer-overflow"
                    | "invalid-conversion-to-integer"
                    | "memory-out-of-bounds"
                    | "table-out-of-bounds"
                    | "indirect-call-null"
                    | "bad-signature"
            )
        ) {
            return Err("unsupported or generic trap class".into());
        }
    } else if !trap.is_null() {
        return Err("non-trap outcome has trap class".into());
    }
    if matches!(outcome, "completed" | "invalid-output") {
        let hex = row.get("output_hex").and_then(serde_json::Value::as_str).ok_or("missing guest output bytes")?;
        let bytes = decode_hex(hex)?;
        let canonical = molten_preserves_shell::parse_canonical_bytes(&bytes);
        if (outcome == "completed") != canonical.is_ok() {
            return Err("differential canonical-output classification mismatch".into());
        }
    }
    if !row.get("hostcalls").is_some_and(serde_json::Value::is_array)
        || !row.get("globals").is_some_and(serde_json::Value::is_array)
        || !row.get("memory_blake3").is_some_and(serde_json::Value::is_string)
    {
        return Err("incomplete normalized state observation".into());
    }
    debug_assert!(!outcome.is_empty());
    debug_assert_eq!(outcome == "trap", !trap.is_null());
    Ok(())
}

fn decode_hex(value: &str) -> Result<Vec<u8>, String> {
    if value.len() > 131072 || !value.len().is_multiple_of(2) {
        return Err("invalid bounded output hex".into());
    }
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let upper = (pair[0] as char).to_digit(16).ok_or("invalid output hex")?;
            let lower = (pair[1] as char).to_digit(16).ok_or("invalid output hex")?;
            u8::try_from(upper.saturating_mul(16).saturating_add(lower)).map_err(|_| "invalid output hex".to_string())
        })
        .collect()
}

pub(super) fn equal(
    value: &serde_json::Value,
    path: molten_preserves_shell::FieldLabel<'_>,
    expected: &str,
) -> Result<(), String> {
    if value.pointer(path.0).and_then(serde_json::Value::as_str) != Some(expected) {
        return Err(format!("external evidence binding mismatch: {}", path.0));
    }
    Ok(())
}
