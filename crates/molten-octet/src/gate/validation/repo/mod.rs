use super::super::*;

mod loader;
pub(in crate::verdict) use self::loader::*;

pub(in crate::verdict) fn parse_effective_command(
    command: &str,
    workspace_config: &WorkspaceLintConfig,
) -> std::result::Result<EffectiveLintCommand, String> {
    let mut tokens = Vec::with_capacity(MAX_OCTET_COMMAND_TOKENS.min(command.len()));
    for token in command.split_whitespace() {
        if tokens.len() >= MAX_OCTET_COMMAND_TOKENS {
            return Err(format!("octet command token count exceeds bound {MAX_OCTET_COMMAND_TOKENS}: {command}"));
        }
        tokens.push(token);
    }
    if tokens.get(..3) != Some(&["cargo", "octet", "check"]) {
        return Err(format!("cannot derive octet metadata from noncanonical command: {command}"));
    }
    let mut scope_tokens: Vec<&str> = Vec::new();
    let mut cargo_check_slice: Option<&[&str]> = None;
    let mut output_format = "human";
    let mut index = 3;
    while index < tokens.len() {
        let token = tokens[index];
        if token == "--" {
            let args_len = tokens.len().saturating_sub(index.saturating_add(1));
            if args_len > MAX_OCTET_COMMAND_TOKENS {
                return Err("octet cargo-check argument count exceeds command token bound".to_string());
            }
            cargo_check_slice = Some(&tokens[index.saturating_add(1)..]);
            break;
        }
        if token == "--output-format" {
            let Some(value) = tokens.get(index.saturating_add(1)) else {
                return Err("missing value after --output-format in octet command".to_string());
            };
            output_format = value;
            index = index.saturating_add(2);
            continue;
        }
        if let Some(value) = token.strip_prefix("--output-format=") {
            output_format = value;
            index = index.saturating_add(1);
            continue;
        }
        if option_takes_value(token) {
            if tokens.get(index.saturating_add(1)).is_none() {
                return Err(format!("missing value after {token} in octet command"));
            }
            index = index.saturating_add(2);
            continue;
        }
        if option_with_inline_value(token) || token == "--cache" {
            index = index.saturating_add(1);
            continue;
        }
        push_token_bounded(&mut scope_tokens, token)?;
        index = index.saturating_add(1);
    }
    let scope_args = if scope_tokens.is_empty() {
        workspace_config.default_scope.clone()
    } else {
        scope_tokens.into_iter().map(str::to_string).collect()
    };
    let cargo_check_args = cargo_check_slice
        .map(|slice| slice.iter().map(|arg| (*arg).to_string()).collect())
        .unwrap_or_else(|| workspace_config.cargo_check_args.clone());
    debug_assert!(tokens.len() >= 3);
    debug_assert!(!output_format.is_empty());
    Ok(EffectiveLintCommand {
        scope_args,
        cargo_check_args,
        output_format: output_format.to_string(),
    })
}

pub(in crate::verdict) fn option_takes_value(token: &str) -> bool {
    matches!(token, "--artifact-dir" | "--baseline" | "--write-baseline")
}

pub(in crate::verdict) fn option_with_inline_value(token: &str) -> bool {
    token.starts_with("--artifact-dir=") || token.starts_with("--baseline=") || token.starts_with("--write-baseline=")
}

pub(in crate::verdict) fn load_workspace_lint_config(
    source: &str,
    manifest_path: &Path,
) -> std::result::Result<WorkspaceLintConfig, String> {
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
    Ok(WorkspaceLintConfig {
        default_scope: string_array_field(octet, "default_scope", manifest_path)?,
        cargo_check_args: string_array_field(octet, "cargo_check_args", manifest_path)?,
    })
}

pub(in crate::verdict) fn string_array_field(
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
pub(in crate::verdict) struct LintConfigHashPayload<'a> {
    pub(in crate::verdict) effective_cargo_check_args: &'a [String],
    pub(in crate::verdict) effective_scope_args: &'a [String],
    pub(in crate::verdict) files: &'a [LintFileHashEntry],
}

#[derive(serde::Serialize)]
pub(in crate::verdict) struct LintFileHashEntry {
    pub(in crate::verdict) hash: Option<String>,
    pub(in crate::verdict) path: String,
}

#[derive(serde::Serialize)]
pub(in crate::verdict) struct LintProfileHashPayload<'a> {
    pub(in crate::verdict) cargo_check_args: &'a [String],
    pub(in crate::verdict) config_hash: &'a str,
    pub(in crate::verdict) output_format: &'a str,
    pub(in crate::verdict) scope_args: &'a [String],
}

pub(in crate::verdict) fn current_config_hash(
    files: &[LintFileHashEntry],
    scope_args: &[String],
    cargo_check_args: &[String],
) -> std::result::Result<String, String> {
    let payload = lint_config_hash_payload(files, scope_args, cargo_check_args)?;
    Ok(b3_full_hash(&payload))
}

pub(in crate::verdict) fn current_profile_hash(
    scope_args: &[String],
    cargo_check_args: &[String],
    target: ProfileHashTarget<'_>,
) -> std::result::Result<String, String> {
    let payload = lint_profile_hash_payload(scope_args, cargo_check_args, target)?;
    Ok(b3_full_hash(&payload))
}

pub(in crate::verdict) fn lint_profile_hash_payload(
    scope_args: &[String],
    cargo_check_args: &[String],
    target: ProfileHashTarget<'_>,
) -> std::result::Result<String, String> {
    serde_json::to_string(&LintProfileHashPayload {
        cargo_check_args,
        config_hash: target.config_hash,
        output_format: target.output_format,
        scope_args,
    })
    .map_err(|error| format!("serialize Octet profile hash payload: {error}"))
}

pub(in crate::verdict) fn lint_config_hash_payload(
    files: &[LintFileHashEntry],
    scope_args: &[String],
    cargo_check_args: &[String],
) -> std::result::Result<String, String> {
    serde_json::to_string(&LintConfigHashPayload {
        effective_cargo_check_args: cargo_check_args,
        effective_scope_args: scope_args,
        files,
    })
    .map_err(|error| format!("serialize Octet configuration hash payload: {error}"))
}

pub(in crate::verdict) struct WorkspaceSnapshot {
    pub(in crate::verdict) manifest_path: PathBuf,
    pub(in crate::verdict) manifest: String,
    pub(in crate::verdict) files: Vec<LintFileHashEntry>,
}
