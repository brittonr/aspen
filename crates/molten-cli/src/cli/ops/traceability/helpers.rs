use super::*;

fn load_spec_source(path: &std::path::Path, changed: bool) -> Outcome<molten::trace_core::SpecSource> {
    let markdown = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    Ok(molten::trace_core::SpecSource {
        source: path.display().to_string(),
        markdown,
        changed,
        default_kind: "evidence".to_string(),
    })
}

pub(super) fn collect_specs_under(
    path: &std::path::Path,
    changed: bool,
    sources: &mut impl Extend<molten::trace_core::SpecSource>,
) -> Outcome<()> {
    let mut pending = vec![path.to_path_buf()];
    while let Some(next) = pending.pop() {
        if !next.exists() {
            continue;
        }
        if next.is_file() {
            if next.file_name().is_some_and(|name| name == std::ffi::OsStr::new("spec.md")) {
                sources.extend([load_spec_source(&next, changed)?]);
            }
            continue;
        }
        let mut entries = std::fs::read_dir(&next)
            .map_err(molten::failures::Failure::from)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(molten::failures::Failure::from)?;
        entries.sort_by_key(|entry| entry.path());
        // Push in reverse so the stack visits entries in sorted order and keeps
        // the depth-first order of the earlier recursion.
        for entry in entries.into_iter().rev() {
            pending.push(entry.path());
        }
    }
    debug_assert!(pending.is_empty());
    debug_assert!(!path.as_os_str().is_empty());
    Ok(())
}

pub(super) fn parse_coverage_inputs(
    root: &std::path::Path,
    coverage_items: Vec<String>,
    exemption_items: Vec<String>,
) -> Outcome<Vec<molten::trace_core::CoverageInput>> {
    let max_entries = coverage_items.len().saturating_add(exemption_items.len());
    let mut coverage = std::collections::BTreeMap::<String, molten::trace_core::CoverageInput>::new();
    for item in coverage_items {
        let fields = split_fields(&item, COVERAGE_FIELDS, FieldLabel("coverage"))?;
        let evidence = evidence_from_fields(root, &fields)?;
        let entry = coverage.entry(fields[0].clone()).or_insert_with(|| molten::trace_core::CoverageInput {
            requirement_id: fields[0].clone(),
            positive: Vec::new(),
            negative: Vec::new(),
            exemption: None,
        });
        match fields[1].as_str() {
            "positive" => entry.positive.push(evidence),
            "negative" => entry.negative.push(evidence),
            other => {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "coverage kind {other} must be positive or negative"
                )));
            }
        }
    }
    for item in exemption_items {
        let fields = split_fields(&item, EXEMPTION_FIELDS, FieldLabel("exemption"))?;
        let entry = coverage.entry(fields[0].clone()).or_insert_with(|| molten::trace_core::CoverageInput {
            requirement_id: fields[0].clone(),
            positive: Vec::new(),
            negative: Vec::new(),
            exemption: None,
        });
        entry.exemption = Some(molten::trace_core::CoverageExemption {
            class: fields[1].clone(),
            evidence: fields[2].clone(),
        });
    }
    debug_assert!(coverage.values().all(|item| !item.requirement_id.is_empty()));
    debug_assert!(coverage.len() <= max_entries);
    Ok(coverage.into_values().collect())
}

pub(super) fn parse_receipt_inputs(
    root: &std::path::Path,
    receipt_paths: Vec<FilePath>,
) -> Outcome<Vec<molten::trace_core::CoverageInput>> {
    let mut sources = Vec::with_capacity(receipt_paths.len());
    for path in receipt_paths {
        let text = std::fs::read_to_string(&path).map_err(molten::failures::Failure::from)?;
        let value = molten::codec::parse_text(&text)?;
        let receipt = molten::trace_core::parse_verification_run_receipt(&value)?;
        let is_target_exists = root.join(&receipt.target).exists();
        sources.push(molten::trace_core::ReceiptCoverageSource {
            value,
            target_exists: is_target_exists,
        });
    }
    molten::trace_core::coverage_from_verification_receipts(&sources)
}

fn evidence_from_fields(
    root: &std::path::Path,
    fields: &[String],
) -> Outcome<molten::trace_core::VerificationArtifact> {
    let target = fields[2].clone();
    let artifact_ref = fields[4].clone();
    let is_target_exists = root.join(&target).exists();
    let is_artifact_present = molten::codec::validate_content_ref(&artifact_ref).is_ok();
    Ok(molten::trace_core::VerificationArtifact {
        target,
        command: fields[3].clone(),
        artifact_refs: vec![artifact_ref.clone()],
        artifact_ref,
        target_exists: is_target_exists,
        artifact_present: is_artifact_present,
        source: "compatibility".to_string(),
        receipt_ref: None,
        expected_decision: "compatibility".to_string(),
        receipt_diagnostics: Vec::new(),
    })
}

pub(super) struct FieldLabel<'a>(pub(super) &'a str);

pub(super) fn split_fields(item: &str, expected: usize, label: FieldLabel<'_>) -> Outcome<Vec<String>> {
    let label = label.0;
    let fields = item.split('|').map(str::to_string).collect::<Vec<_>>();
    if fields.len() != expected {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "{label} entry must have {expected} pipe-delimited fields"
        )));
    }
    if fields.iter().any(|field| field.trim().is_empty()) {
        return Err(molten::failures::Failure::invalid_harness(format!("{label} fields must not be empty")));
    }
    Ok(fields)
}

pub(super) fn write_optional_preserves(path: Option<&FilePath>, value: &preserves::IOValue) -> Outcome<()> {
    let text = molten::codec::to_text(value)?;
    write_optional_text(path, &text)
}

pub(super) fn write_optional_text(path: Option<&FilePath>, text: &str) -> Outcome<()> {
    if let Some(path) = path {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
        }
        std::fs::write(path, text).map_err(molten::failures::Failure::from)?;
    } else {
        println!("{text}");
    }
    Ok(())
}

pub(super) fn run_config_lint(input: ConfigLintCommandInput) -> Outcome<()> {
    let files = read_config_lint_files(&input.root)?;
    let source_pins = read_source_pin_records(&input.root)?;
    let report =
        molten::config_portability_core::build_report(&molten::config_portability_core::Input { files, source_pins })?;
    write_optional_preserves(input.out.as_ref(), &report.value)?;
    write_optional_text(input.summary_out.as_ref(), &render_config_lint_summary(&report))?;
    eprintln!("config-portability report={} decision={}", report.report_ref, report.decision);
    if report.decision == "pass" {
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "config portability denied: {}",
            report.diagnostics.join(DIAGNOSTIC_JOIN_SEPARATOR)
        )))
    }
}

fn read_single_config_lint_file(
    root: &std::path::Path,
    relative_path: &str,
    release_scoped: bool,
) -> Outcome<molten::config_portability_core::FileRecord> {
    let contents = std::fs::read_to_string(root.join(relative_path)).map_err(molten::failures::Failure::from)?;
    Ok(molten::config_portability_core::FileRecord {
        path: relative_path.to_string(),
        contents,
        release_scoped,
    })
}

fn read_config_lint_files(root: &std::path::Path) -> Outcome<Vec<molten::config_portability_core::FileRecord>> {
    let mut records = Vec::with_capacity(CONFIG_LINT_FILES.len());
    for &(relative_path, release_scoped) in CONFIG_LINT_FILES {
        records.push(read_single_config_lint_file(root, relative_path, release_scoped)?);
    }
    Ok(records)
}
