use super::*;

pub(super) fn finding_counts(status: Option<&StatusArtifact>, lint_counts: &OrderedMap<String, u64>) -> FindingCounts {
    let mut counts = FindingCounts::default();
    if let Some(status) = status {
        counts.total = status.total_findings;
        counts.warnings = status.warning_findings;
        counts.errors = status.error_findings;
        counts.autofixable = status.autofixable_findings;
    }
    counts.critical = CRITICAL_LINTS.iter().map(|name| lint_counts.get(*name).copied().unwrap_or(0)).sum();
    counts.uncovered = if counts.total == 0 { 0 } else { counts.total };
    counts
}

pub(super) fn counts_value(counts: &FindingCounts) -> IoValue {
    record("counts", vec![
        record("findings", vec![u64_value(counts.total)]),
        record("warnings", vec![u64_value(counts.warnings)]),
        record("errors", vec![u64_value(counts.errors)]),
        record("autofixable", vec![u64_value(counts.autofixable)]),
        record("critical", vec![u64_value(counts.critical)]),
        record("uncovered", vec![u64_value(counts.uncovered)]),
    ])
}

pub(super) fn checks_value(checks: &[Check]) -> IoValue {
    record("checks", vec![sequence(
        checks.iter().map(|check| record("check", vec![string(check.name), string(check.status)])).collect(),
    )])
}

pub(super) fn optional_ref(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_ref_value(value)
}

#[derive(Clone, Copy)]
pub(super) struct CountBound {
    pub(super) actual: usize,
    pub(super) maximum: usize,
}

#[derive(Clone, Copy)]
pub(super) struct SourceCheckTarget<'a> {
    pub(super) consumer: &'a str,
    pub(super) subject_ref: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct RootManifestFiles<'a> {
    pub(super) cargo: &'a str,
    pub(super) dylint: &'a str,
}

#[cfg(any(test, feature = "test-fixtures"))]
#[derive(Clone, Copy)]
pub(super) struct SyntheticEvidenceRefs<'a> {
    pub(super) object_corpus_ref: &'a str,
    pub(super) fingerprint_ref: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct ReviewWindow<'a> {
    pub(super) profile: &'a str,
    pub(super) as_of: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct FindingKeyInput<'a> {
    pub(super) lint: &'a str,
    pub(super) crate_name: &'a str,
    pub(super) location: &'a str,
    pub(super) config_hash: &'a str,
    pub(super) tool_version: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct RefPrefix<'a>(pub(super) &'a str);

#[derive(Clone, Copy)]
pub(super) struct RawArtifactMeta<'a> {
    pub(super) label: &'static str,
    pub(super) schema: &'a str,
    pub(super) name: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct LedgerEntrySummary<'a> {
    pub(super) decision: &'a str,
    pub(super) artifacts_dir: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct RequiredFileSpec {
    pub(super) name: &'static str,
    pub(super) check_name: &'static str,
}

#[derive(Clone, Copy)]
pub(super) struct ProfileHashTarget<'a> {
    pub(super) output_format: &'a str,
    pub(super) config_hash: &'a str,
}

pub(super) fn ensure_count_at_most(bound: CountBound, label: &str) -> Result<()> {
    if bound.actual <= bound.maximum {
        return Ok(());
    }
    Err(Failure::invalid_harness(format!("{label} count {} exceeds bound {}", bound.actual, bound.maximum)))
}

pub(super) fn insert_bounded<K: Ord, V>(
    values: &mut OrderedMap<K, V>,
    key: K,
    value: V,
    maximum: usize,
    label: &str,
) -> Result<()> {
    if !values.contains_key(&key) {
        let total = values
            .len()
            .checked_add(1)
            .ok_or_else(|| Failure::invalid_harness(format!("{label} count overflow")))?;
        ensure_count_at_most(CountBound { actual: total, maximum }, label)?;
    }
    values.insert(key, value);
    Ok(())
}

pub(super) fn push_finding_bounded(
    values: &mut impl molten_preserves_core::bounded::VecSink<FindingEntry>,
    value: FindingEntry,
) -> bool {
    if values.item_count() >= MAX_OCTET_FINDING_ENTRIES {
        return false;
    }
    values.push_item(value);
    true
}

pub(super) fn push_token_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
) -> std::result::Result<(), String> {
    if values.item_count() >= MAX_OCTET_COMMAND_TOKENS {
        return Err("octet command scope argument count exceeds command token bound".to_string());
    }
    values.push_item(value);
    Ok(())
}

pub(super) fn push_check(
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    name: &'static str,
    pass: bool,
) {
    checks.push_item(Check {
        name,
        status: if pass { "pass" } else { "fail" },
    });
}

pub(super) fn push_diagnostic(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    diagnostic: String,
) {
    if diagnostics.item_count() < MAX_DIAGNOSTICS {
        diagnostics.push_item(diagnostic);
    }
}

pub(super) fn bytes_ref(bytes: &[u8]) -> String {
    content_ref_from_bytes(bytes)
}

// r[impl molten.runtime_spine.canonical_content_refs.scoped_aliases]
pub(super) fn b3_ref_from_bytes(bytes: &[u8]) -> Result<String> {
    let reference = content_ref_from_bytes(bytes);
    Ok(format!("b3:{}", content_ref_hex(&reference)?))
}
