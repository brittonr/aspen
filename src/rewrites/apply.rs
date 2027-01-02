use super::codec::*;
use super::values::*;
use super::walk::*;
use super::*;

pub(super) fn diff_items(root: &Path, input: &RewritePlanInput, query: &RewriteQuery) -> Result<Vec<RewriteDiff>> {
    let mut diffs = Vec::new();
    for rewrite_match in &query.matches {
        let artifact = crate::objects::read_artifact(root, &rewrite_match.artifact_ref)?;
        let payload = crate::objects::read_payload(root, &artifact.artifact_ref)?;
        let old_payload_ref = canonical_hash(&payload)?;
        let RewriteReplacement::StringValue { from, to } = &input.replacement;
        let mut paths = Vec::new();
        let rewritten = rewrite_string_values(RewriteStringValuesInput {
            value: &payload,
            from,
            to,
            path: "$",
            changed_paths: &mut paths,
        })?;
        if paths.is_empty() {
            continue;
        }
        let new_payload_ref = canonical_hash(&rewritten)?;
        let old_preview = preview_text(&payload)?;
        let new_preview = preview_text(&rewritten)?;
        let value = rewrite_diff_value(&RewriteDiffValueInput {
            artifact_ref: &artifact.artifact_ref,
            kind: &artifact.kind,
            old_payload_ref: &old_payload_ref,
            new_payload_ref: &new_payload_ref,
            paths: &paths,
            old_preview: &old_preview,
            new_preview: &new_preview,
        })?;
        push_bounded(
            &mut diffs,
            RewriteDiff {
                artifact_ref: artifact.artifact_ref,
                kind: artifact.kind,
                old_payload_ref,
                new_payload_ref,
                paths,
                old_preview,
                new_preview,
                new_payload: rewritten,
                value,
            },
            MAX_REWRITE_ITEMS,
            "rewrite diffs",
        )?;
    }
    diffs.sort_by(|left, right| left.artifact_ref.cmp(&right.artifact_ref));
    debug_assert!(diffs.len() <= MAX_REWRITE_ITEMS);
    debug_assert!(diffs.windows(2).all(|pair| pair[0].artifact_ref <= pair[1].artifact_ref));
    Ok(diffs)
}

pub(super) struct PlanRefs<'a> {
    pub(super) plan_ref: &'a str,
    pub(super) query: &'a RewriteQuery,
    pub(super) diffs: &'a [RewriteDiff],
    pub(super) impacted_refs: &'a [String],
    pub(super) input: &'a RewritePlanInput,
}

pub(super) fn plan_refs(input: &PlanRefs<'_>) -> Result<Vec<String>> {
    let mut refs = vec![
        input.plan_ref.to_string(),
        input.query.query_ref.clone(),
        canonical_hash(&input.query.receipt_value)?,
    ];
    refs.extend(input.diffs.iter().map(|diff| diff.artifact_ref.clone()));
    refs.extend(input.diffs.iter().map(|diff| diff.new_payload_ref.clone()));
    refs.extend(input.impacted_refs.iter().cloned());
    refs.extend(input.input.policy_refs.as_slice().iter().cloned());
    refs.extend(input.input.capability_refs.as_slice().iter().cloned());
    refs.extend(input.input.transcript_refs.as_slice().iter().cloned());
    refs.extend(input.input.schema_migration_recipe_refs.as_slice().iter().cloned());
    Ok(refs)
}

struct ApplyInstallContext<'a> {
    plan_ref: &'a str,
    preview_receipt_ref: &'a str,
    query_receipt_ref: &'a str,
}

fn install_rewrite_diff(
    root: &Path,
    input: &RewritePlanInput,
    diff: &RewriteDiff,
    context: ApplyInstallContext<'_>,
) -> Result<RewriteInstalledArtifact> {
    let artifact = crate::objects::read_artifact(root, &diff.artifact_ref)?;
    let mut policy_refs = sorted_unique_refs(&merge_refs(&artifact.policy_refs, &input.policy_refs));
    policy_refs.push(context.plan_ref.to_string());
    policy_refs = sorted_unique_refs(&policy_refs);
    let mut evidence_refs = artifact.evidence_refs.clone();
    evidence_refs.push(context.preview_receipt_ref.to_string());
    evidence_refs.push(context.query_receipt_ref.to_string());
    evidence_refs.extend(input.transcript_refs.as_slice().iter().cloned());
    evidence_refs.extend(input.schema_migration_recipe_refs.as_slice().iter().cloned());
    evidence_refs = sorted_unique_refs(&evidence_refs);
    let install = crate::objects::install_artifact(root, &crate::objects::ArtifactInstallInput {
        kind: artifact.kind,
        payload: diff.new_payload.clone(),
        schema_refs: artifact.schema_refs,
        dependency_refs: artifact.dependency_refs,
        effect_manifest_ref: artifact.effect_manifest_ref,
        policy_refs,
        evidence_refs,
        installer_ref: input.planner_ref.clone(),
        capability_refs: input.capability_refs.clone(),
    })?;
    let install_receipt_ref = canonical_hash(&install.receipt_value)?;
    debug_assert!(!install.artifact_ref.is_empty());
    debug_assert!(!install_receipt_ref.is_empty());
    Ok(RewriteInstalledArtifact {
        old_artifact_ref: diff.artifact_ref.clone(),
        new_artifact_ref: install.artifact_ref,
        install_receipt_ref,
    })
}

pub fn apply(root: &Path, input: &RewritePlanInput) -> Result<RewriteApply> {
    let preview = preview(root, input)?;
    if preview.diffs.is_empty() {
        return Err(Failure::invalid_harness("rewrite apply denied because preview has no diffs"));
    }
    let preview_receipt_ref = canonical_hash(&preview.receipt_value)?;
    let query_receipt_ref = canonical_hash(&preview.query.receipt_value)?;
    let mut installed = Vec::new();
    for diff in &preview.diffs {
        let item = install_rewrite_diff(root, input, diff, ApplyInstallContext {
            plan_ref: &preview.plan_ref,
            preview_receipt_ref: &preview_receipt_ref,
            query_receipt_ref: &query_receipt_ref,
        })?;
        push_bounded(&mut installed, item, MAX_REWRITE_ITEMS, "rewrite installed artifacts")?;
    }
    let mut refs = vec![preview.plan_ref.clone(), preview_receipt_ref, query_receipt_ref];
    for item in &installed {
        refs.push(item.old_artifact_ref.clone());
        refs.push(item.new_artifact_ref.clone());
        refs.push(item.install_receipt_ref.clone());
    }
    let apply_subject = local_ref("rewrite-apply", &refs)?;
    let receipt_value = rewrite_receipt_value(&RewriteReceiptValueInput {
        operation: "apply",
        decision: "pass",
        subject_ref: &apply_subject,
        refs: &refs,
        diagnostics: &[],
        checks: &[
            ("artifact-creation", "pass"),
            ("no-in-place-mutation", "pass"),
            ("preview-ref-binding", "pass"),
            ("upgrade-session-hook-ready", "pass"),
        ],
    })?;
    debug_assert_eq!(installed.len(), preview.diffs.len());
    debug_assert!(receipt_value.is_record());
    Ok(RewriteApply {
        preview,
        installed,
        receipt_value,
    })
}

/// Operator-supplied authority and authenticated source evidence for a rewrite upgrade plan.
#[derive(Debug, Clone, Copy)]
pub struct RewriteUpgradePlanInput<'a> {
    pub session_id: &'a str,
    pub initiator_ref: &'a str,
    pub capability_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub source_gate: &'a crate::daemon_core::AuthenticatedGate,
}

pub fn parse_rewrite_receipt(value: &IoValue) -> Result<RewriteReceipt> {
    let fields = value
        .collect_simple_record("rewrite-receipt-v1", Some(8))
        .ok_or_else(|| Failure::invalid_harness("expected <rewrite-receipt-v1 ...>"))?;
    require_schema(&fields[0], crate::codec::REWRITE_RECEIPT_SCHEMA, crate::codec::FieldLabel("rewrite receipt"))?;
    let checks = parse_checks(&fields[7])?;
    require_check(&checks, "canonical-receipt", crate::codec::FieldLabel("rewrite receipt"))?;
    Ok(RewriteReceipt {
        receipt_ref: canonical_hash(value)?,
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        subject_ref: record_ref(&fields[3], "subject")?,
        refs: record_ref_sequence(&fields[4], "refs")?,
        diagnostics: record_string_sequence(&fields[5], "diagnostics")?,
        value: value.clone(),
    })
}

pub fn rewrite_summary(value: &IoValue) -> Result<String> {
    if let Ok(receipt) = parse_rewrite_receipt(value) {
        debug_assert!(!receipt.operation.is_empty());
        return Ok(format!(
            "rewrite receipt operation={} decision={} subject={} refs={}",
            receipt.operation,
            receipt.decision,
            receipt.subject_ref,
            receipt.refs.len()
        ));
    }
    if let Some(fields) = value.collect_simple_record("rewrite-plan-v1", Some(11)) {
        require_schema(&fields[0], crate::codec::REWRITE_PLAN_SCHEMA, crate::codec::FieldLabel("rewrite plan"))?;
        debug_assert_eq!(fields.fields_iter().count(), 11);
        let diffs = value_to_iovalue(&fields[5]);
        let diff_record = simple_record(&diffs, "diffs", 1)?;
        let diff_count = required_sequence(&diff_record[0], "rewrite plan diffs")?.len();
        return Ok(format!("rewrite plan ref={} diffs={diff_count}", canonical_hash(value)?));
    }
    if let Some(fields) = value.collect_simple_record("rewrite-query-v1", Some(6)) {
        require_schema(&fields[0], crate::codec::REWRITE_QUERY_SCHEMA, crate::codec::FieldLabel("rewrite query"))?;
        debug_assert_eq!(fields.fields_iter().count(), 6);
        return Ok(format!("rewrite query ref={}", canonical_hash(value)?));
    }
    Err(Failure::invalid_harness("unsupported rewrite artifact for show"))
}

pub fn rewrite_query_value(input: &RewriteQueryInput) -> Result<IoValue> {
    validate_query_input(input)?;
    let value = record("rewrite-query-v1", vec![
        string(crate::codec::REWRITE_QUERY_SCHEMA),
        record("scope", vec![
            refs_sequence(&sorted_unique_refs(&input.root_refs)),
            bool_value(input.include_dependencies),
            sequence(sorted_unique_strings(&input.artifact_kinds).as_slice().iter().map(string).collect()),
        ]),
        pattern_value(&input.pattern)?,
        record("visibility", vec![
            refs_sequence(&sorted_unique_refs(&input.policy_refs)),
            refs_sequence(&sorted_unique_refs(&input.capability_refs)),
            refs_sequence(&sorted_unique_refs(&input.hidden_refs)),
        ]),
        record("constraints", vec![sequence(vec![
            record("constraint", vec![string("immutable-artifacts-only")]),
            record("constraint", vec![string("bounded-preserves-patterns")]),
        ])]),
        checks_value(&[
            "canonical-query-ref",
            "visibility-filter",
            "bounded-preserves-pattern",
            "no-text-only-bypass",
        ]),
    ]);
    debug_assert!(value.is_record());
    debug_assert!(value.collect_simple_record("rewrite-query-v1", Some(6)).is_some());
    Ok(value)
}
