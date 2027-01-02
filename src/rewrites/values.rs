use super::codec::*;
use super::*;

pub(super) fn rewrite_plan_value(
    input: &RewritePlanInput,
    query: &RewriteQuery,
    diffs: &[RewriteDiff],
    impacted_refs: &[String],
) -> Result<IoValue> {
    Ok(record("rewrite-plan-v1", vec![
        string(crate::codec::REWRITE_PLAN_SCHEMA),
        record("planner", vec![string(&input.planner_ref), refs_sequence(&input.capability_refs)]),
        record("query", vec![query.query_value.clone(), string(&query.query_ref)]),
        replacement_value(&input.replacement)?,
        record("matches", vec![sequence(
            query.matches.iter().map(|rewrite_match| rewrite_match.value.clone()).collect(),
        )]),
        record("diffs", vec![sequence(diffs.iter().map(|diff| diff.value.clone()).collect())]),
        record("impact", vec![refs_sequence(impacted_refs)]),
        record("transcripts", vec![refs_sequence(&input.transcript_refs)]),
        record("schema-migrations", vec![refs_sequence(&input.schema_migration_recipe_refs)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        checks_value(&[
            "dry-run-preview",
            "artifact-creation-required",
            "no-in-place-mutation",
            "upgrade-session-hook-ready",
            "transcript-validation-hook",
            "schema-migration-hook",
        ]),
    ]))
}

pub(super) struct RewriteMatchValueInput<'a> {
    pub(super) artifact_ref: &'a str,
    pub(super) kind: &'a str,
    pub(super) payload_ref: &'a str,
    pub(super) bindings: &'a [RewriteBinding],
}

pub(super) fn rewrite_match_value(input: &RewriteMatchValueInput<'_>) -> Result<IoValue> {
    validate_ref(input.artifact_ref, crate::codec::FieldLabel("rewrite match artifact ref"))?;
    validate_ref(input.payload_ref, crate::codec::FieldLabel("rewrite match payload ref"))?;
    validate_non_empty(input.kind, crate::codec::FieldLabel("rewrite match kind"))?;
    debug_assert!(!input.artifact_ref.is_empty());
    debug_assert!(!input.kind.is_empty());
    Ok(record("rewrite-match-v1", vec![
        string(crate::codec::REWRITE_MATCH_SCHEMA),
        record("artifact", vec![
            string(input.artifact_ref),
            string(input.kind),
            string(input.payload_ref),
        ]),
        record("paths", vec![sequence(
            input.bindings.iter().map(|binding| string(&binding.path)).collect(),
        )]),
        record("bindings", vec![sequence(
            input
                .bindings
                .iter()
                .map(|binding| {
                    record("binding", vec![
                        string(&binding.path),
                        string(&binding.value_ref),
                        string(&binding.preview),
                    ])
                })
                .collect(),
        )]),
        checks_value(&["canonical-binding-ref", "bounded-path", "visible-result"]),
    ]))
}

pub(super) struct RewriteDiffValueInput<'a> {
    pub(super) artifact_ref: &'a str,
    pub(super) kind: &'a str,
    pub(super) old_payload_ref: &'a str,
    pub(super) new_payload_ref: &'a str,
    pub(super) paths: &'a [String],
    pub(super) old_preview: &'a str,
    pub(super) new_preview: &'a str,
}

pub(super) struct RewriteReceiptValueInput<'a> {
    pub(super) operation: &'a str,
    pub(super) decision: &'a str,
    pub(super) subject_ref: &'a str,
    pub(super) refs: &'a [String],
    pub(super) diagnostics: &'a [String],
    pub(super) checks: &'a [(&'a str, &'a str)],
}

pub(super) fn rewrite_diff_value(input: &RewriteDiffValueInput<'_>) -> Result<IoValue> {
    validate_ref(input.artifact_ref, crate::codec::FieldLabel("rewrite diff artifact ref"))?;
    validate_ref(input.old_payload_ref, crate::codec::FieldLabel("rewrite diff old payload ref"))?;
    validate_ref(input.new_payload_ref, crate::codec::FieldLabel("rewrite diff new payload ref"))?;
    Ok(record("rewrite-diff-v1", vec![
        string(crate::codec::REWRITE_DIFF_SCHEMA),
        record("artifact", vec![string(input.artifact_ref), string(input.kind)]),
        record("payload", vec![string(input.old_payload_ref), string(input.new_payload_ref)]),
        record("paths", vec![sequence(input.paths.iter().map(string).collect())]),
        record("preview", vec![string(input.old_preview), string(input.new_preview)]),
        checks_value(&["structural-rewrite", "old-artifact-preserved", "canonical-new-payload"]),
    ]))
}

pub(super) fn pattern_value(pattern: &RewritePattern) -> Result<IoValue> {
    let (kind, needle) = match pattern {
        RewritePattern::Any => ("any", ""),
        RewritePattern::ArtifactKind(value) => ("artifact-kind", value.as_str()),
        RewritePattern::RecordLabel(value) => ("record-label", value.as_str()),
        RewritePattern::StringEquals(value) => ("string-equals", value.as_str()),
        RewritePattern::StringContains(value) => ("string-contains", value.as_str()),
        RewritePattern::SchemaShapeKind(value) => ("schema-shape-kind", value.as_str()),
        RewritePattern::RefContains(value) => ("ref-contains", value.as_str()),
    };
    validate_pattern(pattern)?;
    Ok(record("pattern", vec![
        string(kind),
        string(needle),
        checks_value(&["bounded-preserves-pattern", "no-ambient-code"]),
    ]))
}

fn replacement_value(replacement: &RewriteReplacement) -> Result<IoValue> {
    match replacement {
        RewriteReplacement::StringValue { from, to } => {
            validate_non_empty(from, crate::codec::FieldLabel("rewrite replacement from string"))?;
            Ok(record("replacement", vec![
                string("string-value"),
                record("from", vec![string(from)]),
                record("to", vec![string(to)]),
                checks_value(&["structural-value-replacement", "canonical-reparse-not-text-bypass"]),
            ]))
        }
    }
}

pub(super) fn rewrite_receipt_value(input: &RewriteReceiptValueInput<'_>) -> Result<IoValue> {
    validate_non_empty(input.operation, crate::codec::FieldLabel("rewrite receipt operation"))?;
    if !matches!(input.decision, "pass" | "deny") {
        return Err(Failure::invalid_harness(format!("unsupported rewrite decision {}", input.decision)));
    }
    validate_ref(input.subject_ref, crate::codec::FieldLabel("rewrite receipt subject ref"))?;
    validate_refs(input.refs, "rewrite receipt ref")?;
    let mut all_checks = vec![("canonical-receipt", "pass")];
    all_checks.extend_from_slice(input.checks);
    debug_assert!(matches!(input.decision, "pass" | "deny"));
    debug_assert!(!all_checks.is_empty());
    Ok(record("rewrite-receipt-v1", vec![
        string(crate::codec::REWRITE_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("subject", vec![string(input.subject_ref)]),
        record("refs", vec![refs_sequence(&sorted_unique_refs(input.refs))]),
        record("diagnostics", vec![sequence(input.diagnostics.iter().map(string).collect())]),
        record("tool", vec![string(TOOL_VERSION)]),
        checks_value_from_pairs(&all_checks),
    ]))
}

pub(super) fn collect_bindings(
    value: &IoValue,
    pattern: &RewritePattern,
    path: &str,
    bindings: &mut impl crate::bounded::VecSink<RewriteBinding>,
) -> Result<()> {
    let mut pending = Vec::with_capacity(1);
    push_bounded(&mut pending, (value.clone(), path.to_string()), MAX_REWRITE_ITEMS, "rewrite scan values")?;
    while let Some((current, current_path)) = pending.pop() {
        if value_matches_pattern(&current, pattern) {
            push_bounded(
                bindings,
                RewriteBinding {
                    path: current_path.clone(),
                    value_ref: canonical_hash(&current)?,
                    preview: preview_text(&current)?,
                },
                MAX_REWRITE_ITEMS,
                "rewrite bindings",
            )?;
        }
        let mut children = Vec::new();
        push_scan_children(&current, &current_path, &mut children)?;
        for child in children.into_iter().rev() {
            push_bounded(&mut pending, child, MAX_REWRITE_ITEMS, "rewrite scan values")?;
        }
    }
    debug_assert!(pending.is_empty());
    debug_assert!(!path.is_empty());
    Ok(())
}

fn push_scan_children(current: &IoValue, current_path: &str, children: &mut Vec<(IoValue, String)>) -> Result<()> {
    match current.value_class() {
        ValueClass::Atomic(_) | ValueClass::Embedded => {}
        ValueClass::Compound(CompoundClass::Record) => {
            let label = record_label_name(current);
            for (index, child) in current.iter().enumerate() {
                push_bounded(
                    children,
                    (value_to_iovalue(&child), format!("{current_path}/{label}/{index}")),
                    MAX_REWRITE_ITEMS,
                    "rewrite scan child values",
                )?;
            }
        }
        ValueClass::Compound(CompoundClass::Sequence) | ValueClass::Compound(CompoundClass::Set) => {
            for (index, child) in current.iter().enumerate() {
                push_bounded(
                    children,
                    (value_to_iovalue(&child), format!("{current_path}/{index}")),
                    MAX_REWRITE_ITEMS,
                    "rewrite scan child values",
                )?;
            }
        }
        ValueClass::Compound(CompoundClass::Dictionary) => {
            for (index, (key, child)) in current.entries().enumerate() {
                push_bounded(
                    children,
                    (value_to_iovalue(&key), format!("{current_path}/key/{index}")),
                    MAX_REWRITE_ITEMS,
                    "rewrite scan child values",
                )?;
                push_bounded(
                    children,
                    (value_to_iovalue(&child), format!("{current_path}/value/{index}")),
                    MAX_REWRITE_ITEMS,
                    "rewrite scan child values",
                )?;
            }
        }
    }
    debug_assert!(children.len() <= MAX_REWRITE_ITEMS);
    debug_assert!(!current_path.is_empty());
    Ok(())
}

fn value_matches_pattern(value: &IoValue, pattern: &RewritePattern) -> bool {
    match pattern {
        RewritePattern::Any => true,
        RewritePattern::ArtifactKind(_) => false,
        RewritePattern::RecordLabel(expected) => {
            value.is_record() && value.label().as_symbol().is_some_and(|label| label.as_ref() == expected.as_str())
        }
        RewritePattern::StringEquals(expected) => {
            value.as_string().is_some_and(|text| text.as_ref() == expected.as_str())
        }
        RewritePattern::StringContains(needle) => value.as_string().is_some_and(|text| text.contains(needle.as_str())),
        RewritePattern::SchemaShapeKind(expected) => value
            .collect_simple_record("shape", None)
            .and_then(|fields| {
                if fields.len() == 0 {
                    None
                } else {
                    fields[0].as_string().map(|text| text.into_owned())
                }
            })
            .is_some_and(|kind| kind == expected.as_str()),
        RewritePattern::RefContains(needle) => to_text(value).is_ok_and(|text| text.contains(needle.as_str())),
    }
}
