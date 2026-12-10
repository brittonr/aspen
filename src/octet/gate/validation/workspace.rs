use super::*;

pub(super) fn parse_effective_command(
    command: &str,
    workspace_config: &WorkspaceOctetConfig,
) -> std::result::Result<EffectiveOctetCommand, String> {
    let mut tokens = Vec::with_capacity(MAX_OCTET_COMMAND_TOKENS.min(command.len()));
    for token in command.split_whitespace() {
        if tokens.len() >= MAX_OCTET_COMMAND_TOKENS {
            return Err(format!("octet command token count exceeds bound {MAX_OCTET_COMMAND_TOKENS}: {command}"));
        }
        tokens.push(token.to_string());
    }
    if tokens.len() < 3 || tokens[0] != "cargo" || tokens[1] != "octet" || tokens[2] != "check" {
        return Err(format!("cannot derive octet metadata from noncanonical command: {command}"));
    }
    let mut scope_args = Vec::new();
    let mut cargo_check_args = None;
    let mut output_format = "human".to_string();
    let mut index = 3;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "--" {
            let args_len = tokens.len().saturating_sub(index + 1);
            if args_len > MAX_OCTET_COMMAND_TOKENS {
                return Err("octet cargo-check argument count exceeds command token bound".to_string());
            }
            cargo_check_args = Some(tokens[index + 1..].to_vec());
            break;
        }
        if token == "--output-format" {
            let Some(value) = tokens.get(index + 1) else {
                return Err("missing value after --output-format in octet command".to_string());
            };
            output_format = value.clone();
            index += 2;
            continue;
        }
        if let Some(value) = token.strip_prefix("--output-format=") {
            output_format = value.to_string();
            index += 1;
            continue;
        }
        if option_takes_value(token) {
            if tokens.get(index + 1).is_none() {
                return Err(format!("missing value after {token} in octet command"));
            }
            index += 2;
            continue;
        }
        if option_with_inline_value(token) || token == "--cache" {
            index += 1;
            continue;
        }
        push_token_bounded(&mut scope_args, token.clone())?;
        index += 1;
    }
    let scope_args = if scope_args.is_empty() {
        workspace_config.default_scope.clone()
    } else {
        scope_args
    };
    let cargo_check_args = cargo_check_args.unwrap_or_else(|| workspace_config.cargo_check_args.clone());
    Ok(EffectiveOctetCommand {
        scope_args,
        cargo_check_args,
        output_format,
    })
}

pub(super) fn option_takes_value(token: &str) -> bool {
    matches!(token, "--artifact-dir" | "--baseline" | "--write-baseline")
}

pub(super) fn option_with_inline_value(token: &str) -> bool {
    token.starts_with("--artifact-dir=") || token.starts_with("--baseline=") || token.starts_with("--write-baseline=")
}

pub(super) fn load_workspace_octet_config(
    source: &str,
    manifest_path: &Path,
) -> std::result::Result<WorkspaceOctetConfig, String> {
    let document = source
        .parse::<toml::Table>()
        .map_err(|error| format!("parse {}: {error}", manifest_path.display()))?;
    let octet = document
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|workspace| workspace.get("metadata"))
        .and_then(toml::Value::as_table)
        .and_then(|metadata| metadata.get("octet"))
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("missing [workspace.metadata.octet] in {}", manifest_path.display()))?;
    Ok(WorkspaceOctetConfig {
        default_scope: string_array_field(octet, "default_scope", manifest_path)?,
        cargo_check_args: string_array_field(octet, "cargo_check_args", manifest_path)?,
    })
}

pub(super) fn string_array_field(
    table: &toml::Table,
    key: &str,
    manifest_path: &Path,
) -> std::result::Result<Vec<String>, String> {
    let values = table
        .get(key)
        .and_then(toml::Value::as_array)
        .ok_or_else(|| format!("missing `{key}` array in {}", manifest_path.display()))?;
    values
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(ToOwned::to_owned)
                .ok_or_else(|| format!("`{key}` must contain only strings in {}", manifest_path.display()))
        })
        .collect()
}

#[derive(serde::Serialize)]
pub(super) struct OctetConfigHashPayload<'a> {
    pub(super) effective_cargo_check_args: &'a [String],
    pub(super) effective_scope_args: &'a [String],
    pub(super) files: &'a [OctetFileHashEntry],
}

#[derive(serde::Serialize)]
pub(super) struct OctetFileHashEntry {
    pub(super) hash: Option<String>,
    pub(super) path: String,
}

#[derive(serde::Serialize)]
pub(super) struct OctetProfileHashPayload<'a> {
    pub(super) cargo_check_args: &'a [String],
    pub(super) config_hash: &'a str,
    pub(super) output_format: &'a str,
    pub(super) scope_args: &'a [String],
}

pub(super) fn current_config_hash(
    files: &[OctetFileHashEntry],
    scope_args: &[String],
    cargo_check_args: &[String],
) -> std::result::Result<String, String> {
    let payload = octet_config_hash_payload(files, scope_args, cargo_check_args)?;
    Ok(b3_full_hash(&payload))
}

pub(super) fn current_profile_hash(
    scope_args: &[String],
    cargo_check_args: &[String],
    output_format: &str,
    config_hash: &str,
) -> std::result::Result<String, String> {
    let payload = octet_profile_hash_payload(scope_args, cargo_check_args, output_format, config_hash)?;
    Ok(b3_full_hash(&payload))
}

pub(super) fn octet_profile_hash_payload(
    scope_args: &[String],
    cargo_check_args: &[String],
    output_format: &str,
    config_hash: &str,
) -> std::result::Result<String, String> {
    serde_json::to_string(&OctetProfileHashPayload {
        cargo_check_args,
        config_hash,
        output_format,
        scope_args,
    })
    .map_err(|error| format!("serialize Octet profile hash payload: {error}"))
}

pub(super) fn octet_config_hash_payload(
    files: &[OctetFileHashEntry],
    scope_args: &[String],
    cargo_check_args: &[String],
) -> std::result::Result<String, String> {
    serde_json::to_string(&OctetConfigHashPayload {
        effective_cargo_check_args: cargo_check_args,
        effective_scope_args: scope_args,
        files,
    })
    .map_err(|error| format!("serialize Octet configuration hash payload: {error}"))
}

pub(super) struct WorkspaceSnapshot {
    pub(super) manifest_path: PathBuf,
    pub(super) manifest: String,
    pub(super) files: Vec<OctetFileHashEntry>,
}

// Workspace-evaluation adapters (gate, baseline and remediation over a local Octet run) capture one
// capability-scoped observation of the working directory; metadata validation consumes these bytes
// and never consults process environment or the filesystem. In-node source-gate consumers use
// `built_workspace`; release promotion observes the candidate root it names with
// `capture_workspace_in`.
pub(super) fn capture_workspace() -> std::result::Result<WorkspaceSnapshot, String> {
    if let Some(snapshot) = pinned_workspace_snapshot() {
        return Ok(snapshot);
    }
    let root = cap_std::fs::Dir::open_ambient_dir(".", cap_std::ambient_authority())
        .map_err(|error| format!("current_dir: {error}"))?;
    capture_workspace_in(&root)
}

/// One observation of the root `Cargo.toml` and `dylint.toml` under `root`.
pub(super) fn capture_workspace_in(root: &cap_std::fs::Dir) -> std::result::Result<WorkspaceSnapshot, String> {
    let manifest_path = PathBuf::from("Cargo.toml");
    let manifest = root
        .read_to_string(&manifest_path)
        .map_err(|error| format!("read {}: {error}", manifest_path.display()))?;
    let files = ["Cargo.toml", "dylint.toml"]
        .into_iter()
        .map(|path| OctetFileHashEntry {
            hash: root.read(path).ok().and_then(|bytes| b3_ref_from_bytes(&bytes).ok()),
            path: path.to_string(),
        })
        .collect();
    Ok(WorkspaceSnapshot {
        manifest_path,
        manifest,
        files,
    })
}

pub(super) fn b3_full_hash(input: &str) -> String {
    format!("b3:{}", blake3::hash(input.as_bytes()).to_hex())
}

pub(super) enum DeltaKind {
    NewOrIncreased,
    Removed,
}

pub(super) struct OctetBaselineReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) baseline_ref: &'a str,
    pub(super) status_ref: &'a str,
    pub(super) new_findings: &'a [FindingEntry],
    pub(super) removed_findings: &'a [FindingEntry],
    pub(super) unchanged_findings: &'a [FindingEntry],
    pub(super) critical_unreviewed: &'a [FindingEntry],
    pub(super) review_refs: &'a [String],
    pub(super) expired: bool,
    pub(super) diagnostics: &'a [String],
    pub(super) checks: &'a [Check],
}

pub(super) struct OctetWarningBaselineValueInput<'a> {
    pub(super) run: &'a CurrentOctetRun,
    pub(super) created_at: &'a str,
    pub(super) expires_at: &'a str,
    pub(super) target_next: u64,
    pub(super) source_snapshot_ref: &'a str,
    pub(super) checks: &'a [Check],
}

pub(super) fn load_current_octet_run(
    artifacts_dir: &Path,
    workspace: &std::result::Result<WorkspaceSnapshot, String>,
    checks: &mut impl crate::bounded::VecSink<Check>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<CurrentOctetRun> {
    let command =
        read_required_file(artifacts_dir, COMMAND_NAME, "baseline-command-artifact-present", checks, diagnostics);
    let status_file =
        read_required_file(artifacts_dir, STATUS_NAME, "baseline-status-artifact-present", checks, diagnostics);
    let summary =
        read_required_file(artifacts_dir, SUMMARY_NAME, "baseline-summary-artifact-present", checks, diagnostics);
    let object_corpus = read_required_file(
        artifacts_dir,
        OBJECT_CORPUS_RECEIPT_NAME,
        "baseline-object-corpus-artifact-present",
        checks,
        diagnostics,
    );
    let Some(status_file) = status_file else {
        return Err(MoltenError::invalid_harness("octet baseline requires status.json"));
    };
    let Some(summary) = summary else {
        return Err(MoltenError::invalid_harness("octet baseline requires summary.txt"));
    };
    let Some(object_corpus) = object_corpus else {
        return Err(MoltenError::invalid_harness("octet baseline requires object-corpus-receipt.json"));
    };
    let Some(status) = parse_status(Some(&status_file), checks, diagnostics) else {
        return Err(MoltenError::invalid_harness("octet baseline requires parseable status.json"));
    };
    validate_command(command.as_ref(), checks, diagnostics);
    validate_metadata_binding(command.as_ref(), Some(&status), workspace, checks, diagnostics);
    let has_valid_object_corpus = validate_object_corpus(Some(&object_corpus), checks, diagnostics).is_some();
    if !has_valid_object_corpus {
        return Err(MoltenError::invalid_harness("octet baseline requires valid object corpus receipt"));
    }
    let (findings, parsed_count) = parse_summary_findings(&summary, &status);
    let unkeyed_findings = status.total_findings.saturating_sub(parsed_count);
    push_check(checks, "baseline-findings-keyed", unkeyed_findings == 0);
    if unkeyed_findings > 0 {
        push_diagnostic(diagnostics, format!("summary omitted stable keys for {unkeyed_findings} findings"));
    }
    Ok(CurrentOctetRun {
        status_ref: status_file.artifact_ref,
        summary_ref: summary.artifact_ref,
        object_corpus_ref: object_corpus.artifact_ref,
        status,
        findings,
        unkeyed_findings,
    })
}
