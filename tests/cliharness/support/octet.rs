use super::runner::*;

pub(crate) fn write_octet_artifacts(dir: &std::path::Path) -> CliResult<()> {
    write_octet_artifacts_with(dir, OCTET_WARNING_STATUS, OCTET_WARNING_SUMMARY)
}

pub(crate) fn write_octet_artifacts_with(
    dir: &std::path::Path,
    status: impl AsRef<str>,
    summary: &str,
) -> CliResult<()> {
    std::fs::write(dir.join("command.txt"), "cargo octet check --artifact-dir target/octet\n")?;
    std::fs::write(dir.join("status.json"), status.as_ref())?;
    std::fs::write(dir.join("summary.txt"), summary)?;
    std::fs::write(dir.join("object-corpus-receipt.json"), OCTET_OBJECT_CORPUS)?;
    Ok(())
}

pub(crate) const OCTET_WARNING_STATUS: &str = r#"{
  "status": "warning-only",
  "exit_code": 0,
  "output_format": "human",
  "metadata": {
    "tool_name": "cargo-octet",
    "tool_version": "0.1.0",
    "rustc_version": "rustc 1.96.0-nightly",
    "toolchain": "nightly-2026-03-21-x86_64-unknown-linux-gnu",
    "profile_name": "workspace-metadata",
    "profile_hash": "b3:profile",
    "config_hash": "b3:config"
  },
  "total_findings": 1,
  "warning_findings": 1,
  "error_findings": 0,
  "autofixable_findings": 0,
  "cargo_process_exit": {"classification": "success", "code": 0}
}"#;

pub(crate) const OCTET_WARNING_SUMMARY: &str = "--- octet summary ---\nStatus: warning-only\nFindings: 1\nWarnings: 1\nErrors: 0\n\nBy lint:\n  no_unwrap 1\n\nIndex:\n";

pub(crate) fn octet_noncritical_status(total: u64) -> CliResult<String> {
    let (config_hash, profile_hash) = current_octet_hashes()?;
    debug_assert!(!config_hash.is_empty());
    debug_assert!(!profile_hash.is_empty());
    Ok(format!(
        r#"{{
  "status": "warning-only",
  "exit_code": 0,
  "output_format": "human",
  "metadata": {{
    "tool_name": "cargo-octet",
    "tool_version": "0.1.0",
    "rustc_version": "rustc 1.96.0-nightly",
    "toolchain": "nightly-2026-03-21-x86_64-unknown-linux-gnu",
    "profile_name": "workspace-metadata",
    "profile_hash": "{profile_hash}",
    "config_hash": "{config_hash}"
  }},
  "total_findings": {total},
  "warning_findings": {total},
  "error_findings": 0,
  "autofixable_findings": 0,
  "cargo_process_exit": {{"classification": "success", "code": 0}}
}}"#
    ))
}

#[derive(serde::Serialize)]
pub(crate) struct CliOctetConfigPayload<'a> {
    pub(crate) effective_cargo_check_args: &'a [&'a str],
    pub(crate) effective_scope_args: &'a [&'a str],
    pub(crate) files: &'a [CliOctetFileHashEntry<'a>],
}

#[derive(serde::Serialize)]
pub(crate) struct CliOctetFileHashEntry<'a> {
    pub(crate) hash: Option<String>,
    pub(crate) path: &'a str,
}

#[derive(serde::Serialize)]
pub(crate) struct CliOctetProfilePayload<'a> {
    pub(crate) cargo_check_args: &'a [&'a str],
    pub(crate) config_hash: &'a str,
    pub(crate) output_format: &'a str,
    pub(crate) scope_args: &'a [&'a str],
}

pub(crate) fn current_octet_hashes() -> CliResult<(String, String)> {
    let manifest: toml::Table = std::fs::read_to_string(manifest_dir().join("Cargo.toml"))?.parse()?;
    let cargo_check_args = workspace_octet_strings(&manifest, "cargo_check_args");
    let cargo_check_args: Vec<&str> = cargo_check_args.iter().map(String::as_str).collect();
    let scope_args = workspace_octet_strings(&manifest, "default_scope");
    let scope_args: Vec<&str> = scope_args.iter().map(String::as_str).collect();
    let files = [
        CliOctetFileHashEntry {
            hash: file_hash(&manifest_dir().join("Cargo.toml")),
            path: "Cargo.toml",
        },
        CliOctetFileHashEntry {
            hash: file_hash(&manifest_dir().join("dylint.toml")),
            path: "dylint.toml",
        },
    ];
    let config_payload = serde_json::to_string(&CliOctetConfigPayload {
        effective_cargo_check_args: &cargo_check_args,
        effective_scope_args: &scope_args,
        files: &files,
    })?;
    let config_hash = b3_full_hash(&config_payload);
    let profile_payload = serde_json::to_string(&CliOctetProfilePayload {
        cargo_check_args: &cargo_check_args,
        config_hash: &config_hash,
        output_format: "human",
        scope_args: &scope_args,
    })?;
    let profile_hash = b3_full_hash(&profile_payload);
    debug_assert!(!config_hash.is_empty());
    debug_assert!(!profile_hash.is_empty());
    Ok((config_hash, profile_hash))
}

/// Reads a string array from `[workspace.metadata.octet]`, as the gate does, so the fixture hashes
/// follow scope changes instead of pinning the scope.
pub(crate) fn workspace_octet_strings(manifest: &toml::Table, key: &str) -> Vec<String> {
    let octet = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("metadata"))
        .and_then(|metadata| metadata.get("octet"));
    let values = octet.and_then(|octet| octet.get(key)).and_then(toml::Value::as_array);
    values.map_or_else(Vec::new, |values| values.iter().filter_map(toml::Value::as_str).map(str::to_string).collect())
}

pub(crate) fn file_hash(path: &std::path::Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| format!("b3:{}", blake3::hash(&bytes).to_hex()))
}

pub(crate) fn b3_full_hash(input: &str) -> String {
    format!("b3:{}", blake3::hash(input.as_bytes()).to_hex())
}

pub(crate) const OCTET_NONCRITICAL_SUMMARY_ONE: &str = "--- octet summary ---\nStatus: warning-only\nFindings: 1\nWarnings: 1\nErrors: 0\n\nBy lint:\n  function_length 1\n\nIndex:\n  F1 function_length molten src/example.rs:10\n";

pub(crate) const OCTET_NONCRITICAL_SUMMARY_TWO: &str = "--- octet summary ---\nStatus: warning-only\nFindings: 2\nWarnings: 2\nErrors: 0\n\nBy lint:\n  function_length 1\n  bool_naming 1\n\nIndex:\n  F1 function_length molten src/example.rs:10\n  F2 bool_naming molten src/example.rs:20\n";

pub(crate) const OCTET_OBJECT_CORPUS: &str = r#"{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":6,"source_paths":["src/job/dag.rs","src/main.rs","src/node/daemon.rs","src/node/runtime.rs","src/octet/gate.rs","src/upgrades/mod.rs"],"object_set_hash":"b3:0000000000000000000000000000000000000000000000000000000000000000","pure_cache_blocked_count":6}"#;

pub(crate) const CLI_OBJECT_CORPUS: &str = r#"{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":2,"source_paths":["src/main.rs","src/octet/gate.rs"],"object_set_hash":"b3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","pure_cache_blocked_count":2}"#;
