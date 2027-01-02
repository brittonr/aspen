use super::*;

pub(super) fn run_workspace_check(input: ScanInput) -> Outcome<()> {
    let sources = collect_spec_sources(&input.root)?;
    let mut requirements = molten::trace_core::requirements_from_sources(&sources)?;
    if input.changed_only {
        requirements.retain(|requirement| requirement.changed);
    }
    if !input.requirements.is_empty() {
        let selected = input.requirements.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>();
        requirements.retain(|requirement| selected.contains(requirement.id.as_str()));
        let found = requirements
            .iter()
            .map(|requirement| requirement.id.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let missing = selected.difference(&found).copied().collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "requested requirements are absent from {}: {}",
                input.root.display(),
                missing.join(", ")
            )));
        }
    }
    let raw_coverage = parse_coverage_inputs(&input.root, input.coverage, input.exemptions)?;
    let receipt_coverage = parse_receipt_inputs(&input.root, input.receipts)?;
    let coverage =
        molten::trace_core::merge_coverage_inputs(raw_coverage.into_iter().chain(receipt_coverage).collect())?;
    let manifest = molten::trace_core::build_traceability_manifest(&molten::trace_core::TraceabilityInput {
        requirements,
        coverage,
        require_receipt_backed: input.require_receipt_backed,
    })?;
    write_optional_preserves(input.out.as_ref(), &manifest.value)?;
    let summary = molten::trace_core::render_summary(&manifest.summary)?;
    write_optional_text(input.summary_out.as_ref(), &summary)?;
    if let Some(readback_out) = input.readback_out.as_ref() {
        let readback = molten::trace_core::build_verification_readback(&manifest)?;
        let rendered = molten::trace_core::render_verification_readback(&readback)?;
        write_optional_text(Some(readback_out), &rendered)?;
    }
    println!(
        "traceability ref={} decision={} covered={} missing-negative={} stale={} compatibility-only={}",
        manifest.manifest_ref,
        manifest.decision,
        manifest.summary.covered.len(),
        manifest.summary.missing_negative.len(),
        manifest.summary.stale_reference.len(),
        manifest.summary.compatibility_only.len()
    );
    if manifest.decision == "pass" {
        debug_assert!(!manifest.manifest_ref.is_empty());
        debug_assert_eq!(manifest.decision, "pass");
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "requirement traceability denied: {}",
            summary.replace('\n', "; ")
        )))
    }
}

pub(super) fn run_verification_run(input: VerificationRunCommandInput) -> Outcome<()> {
    let receipt = molten::trace_core::build_verification_run_receipt(&molten::trace_core::VerificationRunInput {
        requirement_id: input.requirement,
        coverage_kind: input.coverage_kind,
        target: input.target,
        argv: input.argv,
        profile_ref: input.profile_ref,
        toolchain_refs: input.toolchain_refs,
        exit_status: input.exit_status,
        stdout_ref: input.stdout_ref,
        stderr_ref: input.stderr_ref,
        artifact_refs: input.artifact_refs,
    })?;
    write_optional_preserves(input.out.as_ref(), &receipt.value)?;
    eprintln!(
        "verification-run receipt={} decision={} requirement={} kind={}",
        receipt.receipt_ref, receipt.decision, receipt.requirement_id, receipt.coverage_kind
    );
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(!receipt.requirement_id.is_empty());
    Ok(())
}

pub(super) fn run_ci_run_receipt(input: CiRunReceiptCommandInput) -> Outcome<()> {
    let junit_text = std::fs::read_to_string(&input.junit).map_err(molten::failures::Failure::from)?;
    let counts = parse_junit_counts(&junit_text)?;
    let receipt = molten::hardening_core::build_ci_test_run_receipt(&molten::hardening_core::CiTestRunInput {
        source_ref: molten::codec::content_ref_from_bytes(input.source_marker.as_bytes()),
        profile_id: input.profile_id,
        command_surface: input.command_surface,
        nextest_config_ref: raw_file_ref(&input.nextest_config)?,
        cargo_metadata_ref: raw_file_ref(&input.cargo_metadata)?,
        binaries_metadata_ref: raw_file_ref(&input.binaries_metadata)?,
        junit_ref: raw_file_ref(&input.junit)?,
        counts,
        decision: input.decision,
        diagnostics: Vec::new(),
        caveats: input.caveats,
    })?;
    write_optional_preserves(input.out.as_ref(), &receipt.value)?;
    eprintln!("ci-test-run receipt={} decision={}", receipt.receipt_ref, receipt.decision);
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(!receipt.decision.is_empty());
    Ok(())
}

pub(super) fn run_nextest_profile_matrix(input: NextestProfileMatrixCommandInput) -> Outcome<()> {
    let config_text = std::fs::read_to_string(&input.nextest_config).map_err(molten::failures::Failure::from)?;
    let config = parse_nextest_config(&config_text)?;
    let profiles = nextest_profiles_from_config(&config)?;
    let matrix =
        molten::hardening_core::build_nextest_profile_matrix(&molten::hardening_core::NextestProfileMatrixInput {
            profiles,
        })?;
    write_optional_preserves(input.out.as_ref(), &matrix.value)?;
    write_optional_text(input.summary_out.as_ref(), &render_nextest_profile_matrix_summary(&matrix))?;
    eprintln!("nextest-profile-matrix ref={} decision={}", matrix.matrix_ref, matrix.decision);
    if matrix.decision == "pass" {
        debug_assert!(!matrix.matrix_ref.is_empty());
        debug_assert_eq!(matrix.decision, "pass");
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "nextest profile matrix denied: {}",
            matrix.diagnostics.join(DIAGNOSTIC_JOIN_SEPARATOR)
        )))
    }
}

fn parse_nextest_config(text: &str) -> Outcome<toml::Value> {
    toml::from_str::<toml::Value>(text)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("invalid nextest config TOML: {error}")))
}

#[derive(Clone, Copy)]
struct FieldKey<'a>(&'a str);

#[derive(Clone, Copy)]
struct NestedKey<'a> {
    table: &'a str,
    field: &'a str,
}

fn nextest_profiles_from_config(config: &toml::Value) -> Outcome<Vec<molten::hardening_core::SemanticProfileInput>> {
    let mut profiles = molten::hardening_core::reviewed_nextest_profile_rows();
    for profile in &mut profiles {
        let id = &profile.profile_id;
        profile.filter_expression =
            nextest_profile_string(config, id, FieldKey(NEXTEST_DEFAULT_FILTER_FIELD))?.unwrap_or_default();
        profile.retry_policy = nextest_retry_policy(config, id)?;
        let junit_key = NestedKey {
            table: NEXTEST_JUNIT_TABLE,
            field: NEXTEST_JUNIT_PATH_FIELD,
        };
        profile.expected_junit_path = nextest_profile_nested_string(config, id, junit_key)?.unwrap_or_default();
    }
    Ok(profiles)
}

fn nextest_retry_policy(config: &toml::Value, profile_id: &str) -> Outcome<String> {
    let retries =
        nextest_profile_integer(config, profile_id, FieldKey(NEXTEST_RETRIES_FIELD))?.unwrap_or(NEXTEST_ZERO_RETRIES);
    let flaky_result =
        nextest_profile_string(config, profile_id, FieldKey(NEXTEST_FLAKY_RESULT_FIELD))?.unwrap_or_default();
    if retries == NEXTEST_ZERO_RETRIES {
        return Ok("zero-retry".to_string());
    }
    if flaky_result == NEXTEST_FLAKY_PASS {
        Ok("retry-pass".to_string())
    } else {
        Ok("retry-diagnostic".to_string())
    }
}

fn nextest_profile_string(config: &toml::Value, profile_id: &str, field: FieldKey<'_>) -> Outcome<Option<String>> {
    nextest_profile_field(config, profile_id, field)?.map_or(Ok(None), |value| {
        value.as_str().map(|text| Some(text.to_string())).ok_or_else(|| {
            molten::failures::Failure::invalid_harness(format!(
                "profile {profile_id} field {} must be a string",
                field.0
            ))
        })
    })
}

fn nextest_profile_nested_string(
    config: &toml::Value,
    profile_id: &str,
    key: NestedKey<'_>,
) -> Outcome<Option<String>> {
    nextest_profile_nested_field(config, profile_id, key)?.map_or(Ok(None), |value| {
        value.as_str().map(|text| Some(text.to_string())).ok_or_else(|| {
            molten::failures::Failure::invalid_harness(format!(
                "profile {profile_id} field {}.{} must be a string",
                key.table, key.field
            ))
        })
    })
}

fn nextest_profile_integer(config: &toml::Value, profile_id: &str, field: FieldKey<'_>) -> Outcome<Option<i64>> {
    nextest_profile_field(config, profile_id, field)?.map_or(Ok(None), |value| {
        value.as_integer().map(Some).ok_or_else(|| {
            molten::failures::Failure::invalid_harness(format!(
                "profile {profile_id} field {} must be an integer",
                field.0
            ))
        })
    })
}

fn nextest_profile_field<'a>(
    config: &'a toml::Value,
    profile_id: &str,
    field: FieldKey<'_>,
) -> Outcome<Option<&'a toml::Value>> {
    let mut current_profile = profile_id;
    for _depth in 0..MAX_NEXTEST_PROFILE_INHERITANCE_DEPTH {
        let Some(table) = nextest_profile_table(config, current_profile) else {
            return Ok(None);
        };
        if let Some(value) = table.get(field.0) {
            return Ok(Some(value));
        }
        let Some(parent) = table.get(NEXTEST_INHERITS_FIELD).and_then(|value| value.as_str()) else {
            return Ok(None);
        };
        current_profile = parent;
    }
    Err(molten::failures::Failure::invalid_harness(format!(
        "profile {profile_id} inheritance exceeds bound"
    )))
}

fn nextest_profile_nested_field<'a>(
    config: &'a toml::Value,
    profile_id: &str,
    key: NestedKey<'_>,
) -> Outcome<Option<&'a toml::Value>> {
    debug_assert!(!profile_id.is_empty());
    debug_assert!(!key.table.is_empty() && !key.field.is_empty());
    let mut current_profile = profile_id;
    for _depth in 0..MAX_NEXTEST_PROFILE_INHERITANCE_DEPTH {
        let Some(table) = nextest_profile_table(config, current_profile) else {
            return Ok(None);
        };
        if let Some(value) =
            table.get(key.table).and_then(|nested| nested.as_table()).and_then(|nested| nested.get(key.field))
        {
            return Ok(Some(value));
        }
        let Some(parent) = table.get(NEXTEST_INHERITS_FIELD).and_then(|value| value.as_str()) else {
            return Ok(None);
        };
        current_profile = parent;
    }
    Err(molten::failures::Failure::invalid_harness(format!(
        "profile {profile_id} inheritance exceeds bound"
    )))
}

fn nextest_profile_table<'a>(
    config: &'a toml::Value,
    profile_id: &str,
) -> Option<&'a toml::map::Map<String, toml::Value>> {
    config
        .get(NEXTEST_PROFILE_TABLE)
        .and_then(|profiles| profiles.as_table())
        .and_then(|profiles| profiles.get(profile_id))
        .and_then(|profile| profile.as_table())
}

fn render_nextest_profile_matrix_summary(matrix: &molten::hardening_core::NextestProfileMatrix) -> String {
    let diagnostics = if matrix.diagnostics.is_empty() {
        "none".to_string()
    } else {
        matrix.diagnostics.join(DIAGNOSTIC_JOIN_SEPARATOR)
    };
    format!(
        "nextest-profile-matrix ref={} decision={} diagnostics={}\n",
        matrix.matrix_ref, matrix.decision, diagnostics
    )
}
