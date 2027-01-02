use super::super::super::*;

pub(in crate::verdict) fn validate_command(
    command: Option<&GateFile>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> bool {
    let Some(command) = command else {
        push_check(checks, "command-shape", false);
        return false;
    };
    let normalized = command.text.trim();
    let has_canonical_command_shape =
        normalized.starts_with("cargo octet check") && normalized.contains("--artifact-dir");
    push_check(checks, "command-shape", has_canonical_command_shape);
    if !has_canonical_command_shape {
        push_diagnostic(diagnostics, format!("noncanonical octet command: {normalized}"));
    }
    has_canonical_command_shape
}

pub(in crate::verdict) fn validate_metadata_binding(
    command: Option<&GateFile>,
    status: Option<&StatusArtifact>,
    workspace: &std::result::Result<WorkspaceSnapshot, String>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> bool {
    let Some(command) = command else {
        push_check(checks, "status-config-current", false);
        push_check(checks, "status-profile-current", false);
        return false;
    };
    let Some(status) = status else {
        push_check(checks, "status-config-current", false);
        push_check(checks, "status-profile-current", false);
        return false;
    };
    let expected = match expected_metadata_for_command(command.text.trim(), workspace) {
        Ok(expected) => expected,
        Err(message) => {
            push_check(checks, "status-config-current", false);
            push_check(checks, "status-profile-current", false);
            push_diagnostic(diagnostics, message);
            return false;
        }
    };
    let is_status_config_current = status.metadata.config_hash == expected.config_hash;
    let is_status_profile_current = status.metadata.profile_hash == expected.profile_hash;
    debug_assert!(!expected.config_hash.is_empty());
    debug_assert!(!expected.profile_hash.is_empty());
    push_check(checks, "status-config-current", is_status_config_current);
    push_check(checks, "status-profile-current", is_status_profile_current);
    if !is_status_config_current {
        push_diagnostic(
            diagnostics,
            format!("stale octet config hash: status={} current={}", status.metadata.config_hash, expected.config_hash),
        );
    }
    if !is_status_profile_current {
        push_diagnostic(
            diagnostics,
            format!(
                "stale octet profile hash: status={} current={}",
                status.metadata.profile_hash, expected.profile_hash
            ),
        );
    }
    is_status_config_current && is_status_profile_current
}

pub(in crate::verdict) fn expected_metadata_for_command(
    command: &str,
    workspace: &std::result::Result<WorkspaceSnapshot, String>,
) -> std::result::Result<ExpectedMetadata, String> {
    let workspace = workspace.as_ref().map_err(Clone::clone)?;
    let workspace_config = load_workspace_lint_config(&workspace.manifest, &workspace.manifest_path)?;
    let effective = parse_effective_command(command, &workspace_config)?;
    let config_hash = current_config_hash(&workspace.files, &effective.scope_args, &effective.cargo_check_args)?;
    let profile_hash = current_profile_hash(&effective.scope_args, &effective.cargo_check_args, ProfileHashTarget {
        output_format: &effective.output_format,
        config_hash: &config_hash,
    })?;
    Ok(ExpectedMetadata {
        config_hash,
        profile_hash,
    })
}
