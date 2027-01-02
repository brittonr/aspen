use super::*;

pub(super) fn read_source_pin_records(
    root: &std::path::Path,
) -> Outcome<Vec<molten::config_portability_core::SourcePinRecord>> {
    let cargo_lock = std::fs::read_to_string(root.join("Cargo.lock")).map_err(molten::failures::Failure::from)?;
    let flake = std::fs::read_to_string(root.join("flake.nix")).map_err(molten::failures::Failure::from)?;
    let cargo_revisions = cargo_private_revisions(&cargo_lock);
    let nix_revisions = nix_private_revisions(&flake);
    let mut dependencies = std::collections::BTreeSet::new();
    dependencies.extend(cargo_revisions.keys().cloned());
    dependencies.extend(nix_revisions.keys().cloned());
    Ok(dependencies
        .into_iter()
        .map(|dependency| molten::config_portability_core::SourcePinRecord {
            cargo_revision: cargo_revisions.get(&dependency).cloned().unwrap_or_else(|| "missing".to_string()),
            nix_revision: nix_revisions.get(&dependency).cloned().unwrap_or_else(|| "missing".to_string()),
            dependency,
        })
        .collect())
}

fn cargo_private_revisions(lock_text: &str) -> std::collections::BTreeMap<String, String> {
    let mut revisions = std::collections::BTreeMap::new();
    for line in lock_text.lines() {
        let Some(source_start) = line.find(CARGO_SOURCE_PREFIX) else {
            continue;
        };
        let source = &line[source_start.saturating_add(CARGO_SOURCE_PREFIX.len())..];
        if let Some((dependency, revision)) = parse_source_dependency_revision(source) {
            revisions.entry(dependency).or_insert(revision);
        }
    }
    revisions
}

fn nix_private_revisions(flake_text: &str) -> std::collections::BTreeMap<String, String> {
    let mut revisions = std::collections::BTreeMap::new();
    for line in flake_text.lines() {
        let Some(source_start) = line.find(NIX_SOURCE_PREFIX) else {
            continue;
        };
        let source = &line[source_start.saturating_add(NIX_SOURCE_PREFIX.len())..];
        if let Some((dependency, revision)) = parse_source_dependency_revision(source) {
            revisions.entry(dependency).or_insert(revision);
        }
    }
    revisions
}

fn parse_source_dependency_revision(source: &str) -> Option<(String, String)> {
    let (dependency_part, revision_part) = source.split_once(SOURCE_REVISION_SEPARATOR)?;
    let dependency = dependency_part.split_once(GIT_SUFFIX).map(|(name, _suffix)| name).unwrap_or(dependency_part);
    if dependency.is_empty() {
        return None;
    }
    let revision = revision_part.split(TOML_QUOTE).next().unwrap_or_default().trim().to_string();
    if revision.is_empty() {
        return None;
    }
    Some((dependency.to_string(), revision))
}

pub(super) fn render_config_lint_summary(report: &molten::config_portability_core::Report) -> String {
    let diagnostics = if report.diagnostics.is_empty() {
        "none".to_string()
    } else {
        report.diagnostics.join(DIAGNOSTIC_JOIN_SEPARATOR)
    };
    format!(
        "config-portability report={} decision={} compared={} diagnostics={}\n",
        report.report_ref,
        report.decision,
        report.compared_source_pins.join(","),
        diagnostics
    )
}

pub(super) fn run_effective_config(input: EffectiveConfigCommandInput) -> Outcome<()> {
    let sources = parse_effective_config_fields(input.fields)?;
    let readback = molten::effective_config_core::build_readback(&molten::effective_config_core::Input {
        profile_refs: input.profile_refs,
        sources,
        release_mode: input.release_mode,
        diagnostics: Vec::new(),
    })?;
    write_optional_preserves(input.out.as_ref(), &readback.value)?;
    write_optional_text(input.summary_out.as_ref(), &molten::effective_config_core::explain(&readback)?)?;
    eprintln!("effective-config ref={} decision={}", readback.fingerprint_ref, readback.decision);
    if readback.decision == "pass" {
        debug_assert!(!readback.fingerprint_ref.is_empty());
        debug_assert_eq!(readback.decision, "pass");
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "effective config denied: {}",
            readback.diagnostics.join(DIAGNOSTIC_JOIN_SEPARATOR)
        )))
    }
}

fn parse_effective_config_fields(fields: Vec<String>) -> Outcome<Vec<molten::effective_config_core::SourceInput>> {
    let expected_len = fields.len();
    let mut output = Vec::with_capacity(expected_len);
    for field in fields {
        let parts = field.split(EFFECTIVE_CONFIG_FIELD_SEPARATOR).map(str::to_string).collect::<Vec<_>>();
        if parts.len() != EFFECTIVE_CONFIG_FIELD_PARTS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "effective config field must have {EFFECTIVE_CONFIG_FIELD_PARTS} pipe-delimited parts"
            )));
        }
        if parts.iter().take(EFFECTIVE_CONFIG_FIELD_PARTS - 1).any(|part| part.trim().is_empty()) {
            return Err(molten::failures::Failure::invalid_harness("effective config field parts must not be empty"));
        }
        let caveats = if parts[4].trim().is_empty() {
            Vec::new()
        } else {
            parts[4]
                .split(EFFECTIVE_CONFIG_CAVEAT_SEPARATOR)
                .map(str::trim)
                .filter(|caveat| !caveat.is_empty())
                .map(str::to_string)
                .collect()
        };
        output.push(molten::effective_config_core::SourceInput {
            field: parts[0].clone(),
            value: parts[1].clone(),
            source_class: parts[2].clone(),
            source_ref: if parts[3] == EFFECTIVE_CONFIG_NONE_REF {
                None
            } else {
                Some(parts[3].clone())
            },
            admitted_override: parts[2] == "cli-override",
            caveats,
        });
    }
    debug_assert_eq!(output.len(), expected_len);
    debug_assert!(output.iter().all(|item| !item.field.is_empty()));
    Ok(output)
}

pub(super) fn run_context_profile(input: ContextProfileCommandInput) -> Outcome<()> {
    let profile = molten::context_profile_core::Input {
        profile_id: input.profile_id,
        profile_tier: input.profile_tier,
        refs: molten::context_profile_core::RefSet {
            policy_refs: input.policy_refs,
            capability_refs: Vec::new(),
            authority_refs: input.authority_refs,
            resource_refs: input.resource_refs,
            evidence_refs: input.evidence_refs,
            redaction_refs: Vec::new(),
            retention_refs: input.retention_refs,
        },
        allowed_operations: input.allowed_operations,
        caveats: vec!["CLI context profile expansion is evidence-only".to_string()],
    };
    let requirements = molten::context_profile_core::OperationRequirements {
        operation: input.operation,
        require_policy: input.require_policy,
        require_authority: input.require_authority,
        require_resource: input.require_resource,
        require_evidence: input.require_evidence,
        require_retention: input.require_retention,
    };
    let overrides = molten::context_profile_core::OverrideInput {
        policy_refs: Vec::new(),
        authority_refs: input.override_authority_refs,
        resource_refs: Vec::new(),
        evidence_refs: input.override_evidence_refs,
        retention_refs: Vec::new(),
    };
    let expansion = molten::context_profile_core::expand(&profile, &requirements, &overrides)?;
    write_optional_preserves(input.out.as_ref(), &expansion.value)?;
    write_optional_text(input.summary_out.as_ref(), &render_context_profile_summary(&expansion))?;
    eprintln!("context-profile expansion={} decision={}", expansion.expansion_ref, expansion.decision);
    if expansion.decision == "pass" {
        debug_assert!(!expansion.expansion_ref.is_empty());
        debug_assert_eq!(expansion.decision, "pass");
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "context profile expansion denied: {}",
            expansion.diagnostics.join(DIAGNOSTIC_JOIN_SEPARATOR)
        )))
    }
}

fn render_context_profile_summary(expansion: &molten::context_profile_core::Expansion) -> String {
    let diagnostics = if expansion.diagnostics.is_empty() {
        "none".to_string()
    } else {
        expansion.diagnostics.join(DIAGNOSTIC_JOIN_SEPARATOR)
    };
    format!(
        "context-profile profile={} expansion={} decision={} diagnostics={}\n",
        expansion.profile_ref, expansion.expansion_ref, expansion.decision, diagnostics
    )
}

pub(super) fn collect_spec_sources(root: &std::path::Path) -> Outcome<Vec<molten::trace_core::SpecSource>> {
    let mut sources = Vec::new();
    collect_specs_under(&root.join(".cairn/specs"), false, &mut sources)?;
    collect_specs_under(&root.join(".cairn/changes"), true, &mut sources)?;
    Ok(sources)
}

pub(super) fn raw_file_ref(path: &std::path::Path) -> Outcome<String> {
    let bytes = std::fs::read(path).map_err(molten::failures::Failure::from)?;
    Ok(molten::codec::content_ref_from_bytes(&bytes))
}

#[derive(Clone, Copy)]
struct AttrName<'a>(&'a str);

struct JunitCountParts {
    total: u64,
    failed: u64,
    skipped: u64,
}

pub(super) fn parse_junit_counts(text: &str) -> Outcome<molten::hardening_core::CiTestCounts> {
    let total = junit_attribute(text, AttrName(JUNIT_TESTS_ATTRIBUTE))?;
    let failures = junit_optional_attribute(text, AttrName(JUNIT_FAILURES_ATTRIBUTE))?;
    let errors = junit_optional_attribute(text, AttrName(JUNIT_ERRORS_ATTRIBUTE))?;
    let skipped = junit_optional_attribute(text, AttrName(JUNIT_SKIPPED_ATTRIBUTE))?;
    let failed = failures
        .checked_add(errors)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("JUnit failure/error count overflow"))?;
    Ok(molten::hardening_core::CiTestCounts {
        total,
        passed: junit_passed_count(JunitCountParts { total, failed, skipped })?,
        failed,
        skipped,
    })
}

fn junit_passed_count(counts: JunitCountParts) -> Outcome<u64> {
    counts
        .total
        .checked_sub(counts.failed)
        .and_then(|count| count.checked_sub(counts.skipped))
        .ok_or_else(|| molten::failures::Failure::invalid_harness("JUnit passed count underflow"))
}

fn junit_optional_attribute(text: &str, name: AttrName<'_>) -> Outcome<u64> {
    match junit_attribute_value(text, name)? {
        Some(value) => parse_junit_attribute_value(value, name),
        None => Ok(0),
    }
}

fn junit_attribute(text: &str, name: AttrName<'_>) -> Outcome<u64> {
    let Some(value) = junit_attribute_value(text, name)? else {
        return Err(molten::failures::Failure::invalid_harness(format!("JUnit missing {} attribute", name.0)));
    };
    parse_junit_attribute_value(value, name)
}

fn junit_attribute_value<'a>(text: &'a str, name: AttrName<'_>) -> Outcome<Option<&'a str>> {
    let attr = name.0;
    let prefix = format!("{attr}=\" ");
    let compact_prefix = prefix.trim_end();
    let Some(start_index) = text.find(compact_prefix).map(|index| index.saturating_add(compact_prefix.len())) else {
        return Ok(None);
    };
    let rest = &text[start_index..];
    let Some(end_index) = rest.find(JUNIT_QUOTE) else {
        return Err(molten::failures::Failure::invalid_harness(format!("JUnit unterminated {attr} attribute")));
    };
    Ok(Some(&rest[..end_index]))
}

fn parse_junit_attribute_value(value: &str, name: AttrName<'_>) -> Outcome<u64> {
    let attr = name.0;
    value
        .parse::<u64>()
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("JUnit invalid {attr} count: {error}")))
}
