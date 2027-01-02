use super::super::*;

pub(in super::super) fn parse_review_manifest(value: &IoValue) -> Result<ParsedReviewManifest> {
    let fields = value
        .collect_simple_record("octet-review-manifest-v1", Some(6))
        .ok_or_else(|| Failure::invalid_harness("expected <octet-review-manifest-v1 ...>"))?;
    require_schema(
        &fields[0],
        OCTET_REVIEW_MANIFEST_SCHEMA,
        molten_preserves_shell::FieldLabel("octet review manifest"),
    )?;
    Ok(ParsedReviewManifest {
        review_ref: canonical_hash(value)?,
        profile: record_string(&fields[1], "profile")?,
        expires_at: record_string(&fields[2], "expires-at")?,
        finding_keys: record_string_sequence(&fields[3], "finding-keys")?,
    })
}

pub(in super::super) fn finding_is_reviewed(
    finding: &FindingEntry,
    reviews: &[ParsedReviewManifest],
    window: ReviewWindow<'_>,
) -> bool {
    reviews.iter().any(|review| {
        review.profile == window.profile
            && review.expires_at.as_str() >= window.as_of
            && review.finding_keys.iter().any(|key| key == &finding.key)
    })
}

pub(in super::super) fn parse_warning_baseline(value: &IoValue) -> Result<ParsedWarningBaseline> {
    let fields = value
        .collect_simple_record("octet-warning-baseline-v1", Some(14))
        .ok_or_else(|| Failure::invalid_harness("expected <octet-warning-baseline-v1 ...>"))?;
    require_schema(
        &fields[0],
        OCTET_WARNING_BASELINE_SCHEMA,
        molten_preserves_shell::FieldLabel("octet warning baseline"),
    )?;
    let findings = record_finding_entries(&fields[8], "finding-keys")?;
    let _critical_keys = record_string_sequence(&fields[9], "critical-finding-keys")?;
    let allowed_profiles = record_string_sequence(&fields[10], "allowed-profiles")?;
    let burn_down = value_to_iovalue(&fields[11]);
    let burn_down_fields = burn_down
        .collect_simple_record("burn-down", Some(3))
        .ok_or_else(|| Failure::invalid_harness("expected baseline burn-down record"))?;
    let baseline_ref = canonical_hash(value)?;
    let config_hash = record_string(&fields[4], "octet-config-hash")?;
    debug_assert!(!baseline_ref.is_empty());
    debug_assert!(!config_hash.is_empty());
    Ok(ParsedWarningBaseline {
        baseline_ref,
        expires_at: record_string(&fields[3], "expires-at")?,
        config_hash,
        profile_hash: record_string(&fields[5], "octet-profile-hash")?,
        findings,
        allowed_profiles,
        target_next: record_u64(&burn_down_fields[1], "target-next")?,
        review_refs: record_string_sequence(&fields[12], "review-refs")?,
    })
}

pub(in super::super) fn structured_diagnostics_value(
    status_file: &GateFile,
    summary: &GateFile,
    status: &StatusArtifact,
) -> (IoValue, u64) {
    let (findings, parsed_count) = parse_summary_findings(summary, status);
    let unkeyed_findings = status.total_findings.saturating_sub(parsed_count);
    let critical_count = findings.values().filter(|finding| is_critical_lint(&finding.lint)).count() as u64;
    let keyed_status = if unkeyed_findings == 0 { "pass" } else { "fail" };
    let value = record("octet-structured-findings-v1", vec![
        string(molten_preserves_shell::OCTET_STRUCTURED_FINDINGS_SCHEMA),
        record("status", vec![string(&status_file.artifact_ref)]),
        record("summary", vec![string(&summary.artifact_ref)]),
        record("metadata", vec![
            record("config-hash", vec![string(&status.metadata.config_hash)]),
            record("profile-hash", vec![string(&status.metadata.profile_hash)]),
            record("tool", vec![string(format!(
                "{}@{}",
                status.metadata.tool_name, status.metadata.tool_version
            ))]),
        ]),
        record("counts", vec![
            record("total", vec![u64_value(status.total_findings)]),
            record("parsed", vec![u64_value(parsed_count)]),
            record("unkeyed", vec![u64_value(unkeyed_findings)]),
            record("critical", vec![u64_value(critical_count)]),
        ]),
        record("finding-keys", vec![sequence(findings.values().map(finding_entry_value).collect())]),
        record("checks", vec![sequence(vec![
            record("check", vec![string("summary-index-stable-keys"), string(keyed_status)]),
            record("check", vec![string("artifact-ref-binding"), string("pass")]),
        ])]),
    ]);
    debug_assert!(unkeyed_findings <= status.total_findings);
    debug_assert!(critical_count <= findings.len() as u64);
    (value, unkeyed_findings)
}

pub(in super::super) fn parse_summary_findings(
    summary: &GateFile,
    status: &StatusArtifact,
) -> (OrderedMap<String, FindingEntry>, u64) {
    let mut findings = OrderedMap::new();
    let mut parsed_count = 0u64;
    let mut is_parsing_index = false;
    for line in summary.text.lines() {
        let trimmed = line.trim();
        if trimmed == "Index:" {
            is_parsing_index = true;
            continue;
        }
        if !is_parsing_index || trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if let (Some(id), Some(lint), Some(crate_name), Some(location)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
            && id.starts_with('F')
        {
            parsed_count = parsed_count.saturating_add(1);
            record_summary_finding(&mut findings, [lint, crate_name, location], status);
        }
    }
    debug_assert!((findings.len() as u64) <= parsed_count);
    debug_assert!(!summary.artifact_ref.is_empty());
    (findings, parsed_count)
}

fn record_summary_finding(findings: &mut OrderedMap<String, FindingEntry>, fields: [&str; 3], status: &StatusArtifact) {
    let [lint, crate_name, location] = fields;
    debug_assert!(!lint.is_empty());
    debug_assert!(!location.is_empty());
    let key = finding_key(FindingKeyInput {
        lint,
        crate_name,
        location,
        config_hash: &status.metadata.config_hash,
        tool_version: &status.metadata.tool_version,
    });
    let entry = FindingEntry {
        key: key.clone(),
        lint: lint.to_string(),
        crate_name: crate_name.to_string(),
        location: location.to_string(),
        count: 1,
    };
    findings.entry(key).and_modify(|e| e.count = e.count.saturating_add(1)).or_insert(entry);
}

pub(in super::super) fn finding_key(input: FindingKeyInput<'_>) -> String {
    b3_full_hash(&format!(
        "lint={}\ncrate={}\nlocation={}\nconfig={}\ntool=cargo-octet@{}\n",
        input.lint, input.crate_name, input.location, input.config_hash, input.tool_version
    ))
}

pub(in super::super) fn finding_entry_value(finding: &FindingEntry) -> IoValue {
    record("finding-key", vec![
        string(&finding.key),
        string(&finding.lint),
        string(&finding.crate_name),
        string(&finding.location),
        u64_value(finding.count),
    ])
}

pub(in super::super) fn finding_count_delta(
    current: &OrderedMap<String, FindingEntry>,
    baseline: &OrderedMap<String, FindingEntry>,
    kind: DeltaKind,
) -> Vec<FindingEntry> {
    let (primary, secondary) = match kind {
        DeltaKind::NewOrIncreased => (current, baseline),
        DeltaKind::Removed => (baseline, current),
    };
    let mut delta = Vec::with_capacity(primary.len());
    for (key, primary_entry) in primary {
        let secondary_count = secondary.get(key).map_or(0, |entry| entry.count);
        if primary_entry.count > secondary_count {
            let mut entry = primary_entry.clone();
            entry.count = entry.count.saturating_sub(secondary_count);
            delta.push(entry);
        }
    }
    delta
}

pub(in super::super) fn finding_intersection(
    current: &OrderedMap<String, FindingEntry>,
    baseline: &OrderedMap<String, FindingEntry>,
) -> Vec<FindingEntry> {
    let mut intersection = Vec::new();
    for (key, current_entry) in current {
        let Some(count) = baseline.get(key).map(|b| current_entry.count.min(b.count)).filter(|&c| c > 0) else {
            continue;
        };
        let mut entry = current_entry.clone();
        entry.count = count;
        if !push_finding_bounded(&mut intersection, entry) {
            break;
        }
    }
    intersection
}

pub(in super::super) fn critical_keys(findings: &OrderedMap<String, FindingEntry>) -> Vec<String> {
    findings.values().filter(|f| is_critical_lint(&f.lint)).map(|f| f.key.clone()).collect()
}

pub(in super::super) fn is_critical_lint(lint: &str) -> bool {
    CRITICAL_LINTS.iter().any(|critical| critical == &lint)
}

pub(in super::super) fn source_snapshot_ref(run: &CurrentLintRun) -> Result<String> {
    canonical_hash(&record("octet-source-snapshot-v1", vec![
        record("status", vec![string(&run.status_ref)]),
        record("summary", vec![string(&run.summary_ref)]),
        record("object-corpus", vec![string(&run.object_corpus_ref)]),
    ]))
}

fn single_sequence(value: &Value<IoValue>, label: &str, maximum: usize) -> Result<Vec<Value<IoValue>>> {
    let field = single_field(value, label)?;
    let items = field
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness(format!("expected {label} sequence")))?;
    let bound = CountBound {
        actual: items.len(),
        maximum,
    };
    ensure_count_at_most(bound, label)?;
    Ok(items.into_owned())
}

pub(in super::super) fn record_finding_entries(
    value: &Value<IoValue>,
    label: &str,
) -> Result<OrderedMap<String, FindingEntry>> {
    let items = single_sequence(value, label, MAX_OCTET_FINDING_ENTRIES)?;
    let mut findings = OrderedMap::new();
    for item in &items {
        let item = value_to_iovalue(item);
        let fields = item
            .collect_simple_record("finding-key", Some(5))
            .ok_or_else(|| Failure::invalid_harness("expected finding-key record"))?;
        let key = required_string(&fields[0], "finding key")?;
        let entry = FindingEntry {
            key: key.clone(),
            lint: required_string(&fields[1], "finding lint")?,
            crate_name: required_string(&fields[2], "finding crate")?,
            location: required_string(&fields[3], "finding location")?,
            count: required_u64(&fields[4], "finding count")?,
        };
        insert_bounded(&mut findings, key, entry, MAX_OCTET_FINDING_ENTRIES, label)?;
    }
    debug_assert!(findings.len() <= items.len());
    debug_assert!(findings.len() <= MAX_OCTET_FINDING_ENTRIES);
    Ok(findings)
}

fn single_field(value: &Value<IoValue>, label: &str) -> Result<Value<IoValue>> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected {label} record")))?;
    Ok(record[0].clone())
}

pub(in super::super) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    required_string(&single_field(value, label)?, label)
}
pub(in super::super) fn record_u64(value: &Value<IoValue>, label: &str) -> Result<u64> {
    required_u64(&single_field(value, label)?, label)
}
pub(in super::super) fn record_string_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    single_sequence(value, label, MAX_OCTET_STRING_SEQUENCE)?
        .iter()
        .map(|item| required_string(item, label))
        .collect()
}

pub(in super::super) fn require_schema(
    value: &Value<IoValue>,
    expected: &str,
    label: molten_preserves_shell::FieldLabel<'_>,
) -> Result<()> {
    molten_preserves_shell::require_schema_mismatch(value, expected, label)
}

pub(in super::super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    molten_preserves_shell::required_string_field(value, field)
}

pub(in super::super) fn required_u64(value: &Value<IoValue>, field: &str) -> Result<u64> {
    molten_preserves_shell::required_u64_field(value, field)
}
