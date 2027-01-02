use super::super::*;

pub(in crate::remediator) fn classify_source_scope_findings(
    metrics: &RunMetrics,
    focused_object_corpus: Option<&ObjectCorpusMetrics>,
) -> Result<Vec<SourceScopeClassification>> {
    let source_inventory = source_path_inventory(focused_object_corpus)?;
    let mut classifications = Vec::new();
    for finding in &metrics.findings {
        if !is_source_scope_lint(&finding.lint) {
            continue;
        }
        push_bounded(
            &mut classifications,
            classify_source_scope_finding(finding, &source_inventory),
            MAX_SOURCE_SCOPE_CLASSIFICATIONS,
            "source-scope classifications",
        )?;
    }
    Ok(classifications)
}

pub(in crate::remediator) fn source_path_inventory(
    focused_object_corpus: Option<&ObjectCorpusMetrics>,
) -> Result<std::collections::BTreeSet<String>> {
    let mut inventory = std::collections::BTreeSet::new();
    if let Some(corpus) = focused_object_corpus {
        for path in &corpus.source_paths {
            insert_source_path_bounded(&mut inventory, path.clone())?;
        }
    }
    Ok(inventory)
}

pub(in crate::remediator) fn classify_source_scope_finding(
    finding: &FindingIndexEntry,
    source_inventory: &std::collections::BTreeSet<String>,
) -> SourceScopeClassification {
    let normalized_file = workspace_relative_path(&finding.file);
    let (classification, decision, evidence) = source_scope_decision(&finding.file, normalized_file, source_inventory);
    SourceScopeClassification {
        lint: finding.lint.clone(),
        crate_name: finding.crate_name.clone(),
        location: finding.location.clone(),
        file: finding.file.clone(),
        count: finding.count,
        classification,
        decision,
        evidence,
    }
}

pub(in crate::remediator) fn is_source_scope_lint(lint: &str) -> bool {
    lint == MODULE_FILE_COUNT_LINT || lint == UNDERSCORE_MODULE_LINT
}

pub(in crate::remediator) fn workspace_relative_path(file: &str) -> Option<&str> {
    file.strip_prefix(WORKSPACE_PATH_PREFIX)
}

pub(in crate::remediator) fn source_scope_decision(
    file: &str,
    normalized_file: Option<&str>,
    source_inventory: &std::collections::BTreeSet<String>,
) -> (&'static str, &'static str, String) {
    let outcome = if inventory_contains(source_inventory, file, normalized_file) {
        (
            CLASS_MOLTEN_OWNED_SOURCE,
            DECISION_ACTIONABLE,
            "reported path is present in the focused Molten source inventory".to_string(),
        )
    } else if is_integration_test_path(file, normalized_file) {
        (
            CLASS_INTEGRATION_TEST_SOURCE,
            DECISION_ACTIONABLE,
            "reported path is an integration-test source path".to_string(),
        )
    } else if is_registry_or_rustlib_path(file) {
        (
            CLASS_REGISTRY_RUSTLIB_SOURCE,
            DECISION_IGNORE_EXTERNAL,
            "reported path is under a registry or rustlib source root".to_string(),
        )
    } else if normalized_file.is_some_and(|path| path.starts_with(SOURCE_PATH_PREFIX)) {
        (
            CLASS_GENERATED_REMAP_SOURCE,
            DECISION_IGNORE_EXTERNAL,
            "reported <WORKSPACE>/src path is absent from the focused Molten source inventory".to_string(),
        )
    } else {
        (
            CLASS_UNKNOWN_SOURCE,
            DECISION_BLOCKED,
            "reported path is not in the focused inventory and does not match an external source pattern".to_string(),
        )
    };
    debug_assert!(!outcome.0.is_empty());
    debug_assert!(!outcome.1.is_empty());
    outcome
}

pub(in crate::remediator) fn inventory_contains(
    inv: &std::collections::BTreeSet<String>,
    file: &str,
    norm: Option<&str>,
) -> bool {
    inv.contains(file) || norm.is_some_and(|path| inv.contains(path))
}

pub(in crate::remediator) fn is_integration_test_path(file: &str, normalized_file: Option<&str>) -> bool {
    file.starts_with(TEST_PATH_PREFIX) || normalized_file.is_some_and(|path| path.starts_with(TEST_PATH_PREFIX))
}

pub(in crate::remediator) fn is_registry_or_rustlib_path(file: &str) -> bool {
    file.contains(CARGO_REGISTRY_MARKER) || file.starts_with(RUSTC_SOURCE_PREFIX)
}
