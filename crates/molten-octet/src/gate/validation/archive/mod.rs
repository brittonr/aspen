use super::super::*;

mod checks;
pub(in crate::verdict) use self::checks::*;

pub(in crate::verdict) fn parse_status(
    status_file: Option<&GateFile>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Option<StatusArtifact> {
    let Some(status_file) = status_file else {
        push_check(checks, "status-json-parse", false);
        return None;
    };
    match serde_json::from_str::<StatusArtifact>(&status_file.text) {
        Ok(status) => {
            let has_complete_metadata = status.metadata.tool_name == "cargo-octet"
                && !status.metadata.tool_version.is_empty()
                && !status.metadata.rustc_version.is_empty()
                && !status.metadata.toolchain.is_empty()
                && !status.metadata.config_hash.is_empty()
                && !status.metadata.profile_hash.is_empty();
            let has_consistent_exit_status =
                status.exit_code == 0 || status.status == "lint-failure" || status.status == "integration-failure";
            let is_tool_version_supported = status.metadata.tool_version == SUPPORTED_OCTET_TOOL_VERSION;
            push_check(checks, "status-json-parse", true);
            push_check(checks, "status-metadata-complete", has_complete_metadata);
            push_check(checks, "status-tool-version-supported", is_tool_version_supported);
            push_check(checks, "status-exit-consistent", has_consistent_exit_status);
            if !has_complete_metadata {
                push_diagnostic(diagnostics, "status metadata missing required cargo-octet fields".to_string());
            }
            if !is_tool_version_supported {
                push_diagnostic(
                    diagnostics,
                    format!("unsupported cargo-octet version `{}`", status.metadata.tool_version),
                );
            }
            if !has_consistent_exit_status {
                push_diagnostic(
                    diagnostics,
                    format!("status exit_code {} is inconsistent with status `{}`", status.exit_code, status.status),
                );
            }
            debug_assert!(!status_file.text.is_empty());
            debug_assert!(!status_file.artifact_ref.is_empty());
            Some(status)
        }
        Err(error) => {
            push_check(checks, "status-json-parse", false);
            push_diagnostic(diagnostics, format!("malformed status.json: {error}"));
            None
        }
    }
}

pub(in crate::verdict) fn parse_summary_lints(
    summary: Option<&GateFile>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> OrderedMap<String, u64> {
    let Some(summary) = summary else {
        push_check(checks, "summary-lints-parse", false);
        return OrderedMap::new();
    };
    let mut lints = OrderedMap::new();
    let mut is_parsing_lints = false;
    let mut is_bound_exceeded = false;
    for line in summary.text.lines() {
        let trimmed = line.trim();
        if trimmed == "By lint:" {
            is_parsing_lints = true;
            continue;
        }
        if is_parsing_lints && (trimmed.is_empty() || trimmed == "Index:") {
            break;
        }
        if !is_parsing_lints {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let Some(count) = parts.next() else { continue };
        let Ok(count) = count.parse::<u64>() else { continue };
        if !insert_summary_lint(&mut lints, name, count) {
            is_bound_exceeded = true;
            break;
        }
    }
    if is_bound_exceeded {
        push_diagnostic(diagnostics, "summary lint count exceeds configured bound".to_string());
    }
    push_check(checks, "summary-lints-parse", true);
    if lints.is_empty() && summary.text.contains("Findings:") && !summary.text.contains("Findings: 0") {
        push_diagnostic(diagnostics, "summary contains findings but no parseable lint counts".to_string());
    }
    debug_assert!(lints.len() <= MAX_OCTET_SUMMARY_LINTS);
    debug_assert!(!summary.artifact_ref.is_empty());
    lints
}

fn insert_summary_lint(lints: &mut OrderedMap<String, u64>, name: &str, count: u64) -> bool {
    insert_bounded(lints, name.to_string(), count, MAX_OCTET_SUMMARY_LINTS, "summary lint counts").is_ok()
}

fn push_failed_object_corpus_checks(checks: &mut impl molten_preserves_core::bounded::VecSink<Check>) {
    push_check(checks, "object-corpus-json-parse", false);
    push_check(checks, "object-corpus-schema", false);
    push_check(checks, "object-corpus-nonempty", false);
    push_check(checks, "object-corpus-fingerprint", false);
    push_check(checks, "object-corpus-critical-paths", false);
    push_check(checks, SOURCE_SCOPE_OBJECT_CORPUS_CHECK, false);
}

pub(in crate::verdict) fn validate_object_corpus(
    object_corpus: Option<&GateFile>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Option<ObjectCorpusReceipt> {
    let Some(object_corpus) = object_corpus else {
        push_failed_object_corpus_checks(checks);
        return None;
    };
    let Ok(receipt) = serde_json::from_str::<ObjectCorpusReceipt>(&object_corpus.text) else {
        push_failed_object_corpus_checks(checks);
        push_diagnostic(diagnostics, "malformed object corpus receipt JSON".to_string());
        return None;
    };
    evaluate_object_corpus_receipt(receipt, checks, diagnostics)
}

fn evaluate_object_corpus_receipt(
    receipt: ObjectCorpusReceipt,
    checks: &mut impl molten_preserves_core::bounded::VecSink<Check>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Option<ObjectCorpusReceipt> {
    let has_supported_schema =
        receipt.schema.as_deref() == Some(OCTET_OBJECT_CORPUS_SCHEMA) && receipt.schema_version == Some(1);
    let has_objects = receipt.object_count.is_some_and(|count| count > 0);
    let has_object_set_fingerprint = receipt.object_set_hash.as_deref().is_some_and(is_b3_ref);
    let coverage_paths = object_corpus_coverage_paths(&receipt);
    let has_required_source_paths = coverage_paths.as_ref().is_some_and(|paths| {
        REQUIRED_OBJECT_CORPUS_SOURCE_PATHS.iter().all(|required| paths.iter().any(|path| path == required))
    });
    let has_source_scope_paths = coverage_paths.as_ref().is_some_and(|paths| {
        SOURCE_GATE_SOURCE_SCOPE_PATHS.iter().all(|required| {
            paths.iter().any(|path| {
                path == required || (*required == "src/octet/gate.rs" && path == "crates/molten-octet/src/lib.rs")
            })
        })
    });
    push_check(checks, "object-corpus-json-parse", true);
    push_check(checks, "object-corpus-schema", has_supported_schema);
    push_check(checks, "object-corpus-nonempty", has_objects);
    push_check(checks, "object-corpus-fingerprint", has_object_set_fingerprint);
    push_check(checks, "object-corpus-critical-paths", has_required_source_paths);
    push_check(checks, SOURCE_SCOPE_OBJECT_CORPUS_CHECK, has_source_scope_paths);
    if !has_supported_schema {
        push_diagnostic(diagnostics, "object corpus receipt has missing or unsupported schema".to_string());
    }
    if !has_objects {
        push_diagnostic(diagnostics, "object corpus receipt has no focused objects".to_string());
    }
    if !has_object_set_fingerprint {
        push_diagnostic(diagnostics, "object corpus receipt is missing object_set_hash fingerprint".to_string());
    }
    if !has_required_source_paths {
        push_diagnostic(diagnostics, "object corpus receipt does not cover required critical paths".to_string());
    }
    if !has_source_scope_paths {
        push_diagnostic(
            diagnostics,
            "object corpus receipt does not cover required source-gate scope paths".to_string(),
        );
    }
    let has_valid_header = has_supported_schema && has_objects && has_object_set_fingerprint;
    let has_valid_coverage = has_required_source_paths && has_source_scope_paths;
    if has_valid_header && has_valid_coverage {
        debug_assert!(has_supported_schema);
        debug_assert!(has_objects);
        Some(receipt)
    } else {
        None
    }
}

/// `source_closure_ref` binds the gated workspace bytes of every covered source path.
pub(in crate::verdict) fn lint_fingerprint_evidence_value(
    object_corpus: &GateFile,
    receipt: &ObjectCorpusReceipt,
    source_closure_ref: &str,
) -> Result<IoValue> {
    let object_set_hash = receipt
        .object_set_hash
        .as_deref()
        .ok_or_else(|| Failure::invalid_harness("object corpus missing object_set_hash"))?;
    let source_paths = object_corpus_coverage_paths(receipt)
        .ok_or_else(|| Failure::invalid_harness("object corpus missing source_paths"))?;
    let object_count =
        receipt.object_count.ok_or_else(|| Failure::invalid_harness("object corpus missing object_count"))?;
    let pure_cache_blocked = receipt.pure_cache_blocked_count.unwrap_or(0);
    debug_assert!(!object_set_hash.is_empty());
    debug_assert!(!source_closure_ref.is_empty());
    Ok(record("octet-fingerprint-evidence-v1", vec![
        string(molten_preserves_shell::OCTET_FINGERPRINT_EVIDENCE_SCHEMA),
        record("object-corpus", vec![string(&object_corpus.artifact_ref)]),
        record("object-set-hash", vec![string(object_set_hash)]),
        record("source-paths", vec![sequence(source_paths.iter().map(string).collect())]),
        record("object-count", vec![u64_value(object_count)]),
        record("pure-cache-blocked", vec![u64_value(pure_cache_blocked)]),
        record("source-closure", vec![string(source_closure_ref)]),
        checks_value(&[
            Check {
                name: "object-corpus-fingerprint",
                status: "pass",
            },
            Check {
                name: "critical-path-coverage",
                status: "pass",
            },
        ]),
    ]))
}

pub(in crate::verdict) fn object_corpus_coverage_paths(receipt: &ObjectCorpusReceipt) -> Option<Vec<String>> {
    let mut paths = receipt.source_paths.clone()?;
    if let Some(command) = receipt.replay.as_ref().and_then(|replay| replay.command.as_deref()) {
        paths.extend(
            command
                .split_whitespace()
                .filter(|token| token.ends_with(RUST_SOURCE_EXTENSION))
                .map(str::to_string),
        );
    }
    paths.sort();
    paths.dedup();
    Some(paths)
}

pub(in crate::verdict) fn is_b3_ref(value: &str) -> bool {
    is_prefixed_blake3_hex_ref(value, RefPrefix(B3_REF_PREFIX))
}
