use super::*;

pub(super) fn selected_traversal_refs(descriptor: &TraversalDescriptor) -> Vec<String> {
    let visited = descriptor.visited_refs.iter().collect::<std::collections::BTreeSet<_>>();
    descriptor
        .root_refs
        .iter()
        .filter(|reference| !visited.contains(reference))
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(super) fn inventory_ref_set(inventory: &LocalInventorySummary) -> std::collections::BTreeSet<String> {
    inventory.verified_refs.iter().chain(inventory.chunk_refs.iter()).cloned().collect()
}

pub(super) fn inventory_summary_ref(inventory: &LocalInventorySummary) -> String {
    let value = molten_preserves_shell::record("remote-sync-local-inventory-summary-v1", vec![
        molten_preserves_shell::record("verified", vec![string_sequence(&inventory.verified_refs)]),
        molten_preserves_shell::record("chunks", vec![string_sequence(&inventory.chunk_refs)]),
    ]);
    molten_preserves_shell::canonical_hash(&value)
        .unwrap_or_else(|_| molten_preserves_shell::content_ref_from_bytes(b"invalid-local-inventory-summary"))
}

pub(super) struct TraversalPlanReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) descriptor_ref: &'a str,
    pub(super) local_inventory_ref: &'a str,
    pub(super) selected_refs: &'a [String],
    pub(super) already_present_refs: &'a [String],
    pub(super) fetch_refs: &'a [String],
    pub(super) diagnostics: &'a [String],
    pub(super) replayable: bool,
}

pub(super) fn traversal_plan_receipt_value(input: TraversalPlanReceiptInput<'_>) -> preserves::IOValue {
    let TraversalPlanReceiptInput {
        decision,
        descriptor_ref,
        local_inventory_ref,
        selected_refs,
        already_present_refs,
        fetch_refs,
        diagnostics,
        replayable,
    } = input;
    debug_assert!(!descriptor_ref.is_empty());
    debug_assert!(!local_inventory_ref.is_empty());
    molten_preserves_shell::record("remote-sync-traversal-plan-receipt-v1", vec![
        molten_preserves_shell::string(TRAVERSAL_PLAN_RECEIPT_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(decision)]),
        molten_preserves_shell::record("descriptor", vec![molten_preserves_shell::string(descriptor_ref)]),
        molten_preserves_shell::record("local-inventory", vec![molten_preserves_shell::string(local_inventory_ref)]),
        molten_preserves_shell::record("selected", vec![string_sequence(selected_refs)]),
        molten_preserves_shell::record("already-present", vec![string_sequence(already_present_refs)]),
        molten_preserves_shell::record("fetch", vec![string_sequence(fetch_refs)]),
        molten_preserves_shell::record("diagnostics", vec![string_sequence(diagnostics)]),
        molten_preserves_shell::record("replayable", vec![molten_preserves_shell::string(replayable.to_string())]),
        molten_preserves_shell::record("checks", vec![molten_preserves_shell::sequence(vec![
            check_record(
                molten_preserves_shell::FieldLabel("deterministic-order"),
                if replayable { "pass" } else { "fail" },
            ),
            check_record(
                molten_preserves_shell::FieldLabel("receiver-driven-missing-set"),
                if replayable { "pass" } else { "fail" },
            ),
        ])]),
    ])
}

pub(super) fn validate_traversal_refs(refs: &[String], label: &str) -> molten_node_host::error::Result<()> {
    for reference in refs {
        molten_preserves_shell::validate_content_ref(reference).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!(
                "expected canonical content ref for {label}, got {reference}: {error}"
            ))
        })?;
    }
    Ok(())
}

pub(super) fn validate_external_digest_algorithm(algorithm: &str) -> molten_node_host::error::Result<()> {
    match algorithm {
        EXTERNAL_DIGEST_CID_SHA2_256 | EXTERNAL_DIGEST_CID_SHA2_512 | EXTERNAL_DIGEST_BLAKE3 => Ok(()),
        _ => Err(molten_node_host::error::Failure::invalid_harness(format!(
            "unsupported external digest algorithm {algorithm}"
        ))),
    }
}

pub(super) fn string_sequence(values: &[String]) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.iter().map(molten_preserves_shell::string).collect())
}

pub(super) fn check_record(name: molten_preserves_shell::FieldLabel<'_>, status: &str) -> preserves::IOValue {
    molten_preserves_shell::record("check", vec![
        molten_preserves_shell::string(name.as_str()),
        molten_preserves_shell::string(status),
    ])
}

pub(super) fn traversal_descriptor_diagnostics(
    descriptor: &TraversalDescriptor,
) -> molten_node_host::error::Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(TRAVERSAL_DIAGNOSTIC_CAPACITY);
    if !matches!(
        descriptor.traversal_kind.as_str(),
        TRAVERSAL_ARTIFACT_CLOSURE
            | TRAVERSAL_CHUNK_MANIFEST
            | TRAVERSAL_JOB_OUTPUTS
            | TRAVERSAL_SEQUENCE
            | TRAVERSAL_POLICY_DEFINED
    ) {
        diagnostics.push(format!("unsupported traversal kind {}", descriptor.traversal_kind));
    }
    if descriptor.root_refs.is_empty() {
        diagnostics.push("traversal descriptor requires at least one root ref".to_string());
    }
    validate_traversal_refs(&descriptor.root_refs, "traversal root ref")?;
    validate_traversal_refs(&descriptor.visited_refs, "traversal visited ref")?;
    if descriptor.order != TRAVERSAL_ORDER_LEXICOGRAPHIC {
        diagnostics.push(format!("traversal order {} is not deterministic", descriptor.order));
    }
    if !matches!(
        descriptor.inline_policy.as_str(),
        INLINE_POLICY_METADATA_ONLY | INLINE_POLICY_NONE | INLINE_POLICY_ALL | INLINE_POLICY_STEM_ONLY
    ) {
        diagnostics.push(format!("unsupported traversal inline policy {}", descriptor.inline_policy));
    }
    if descriptor.resource_bound < MIN_TRAVERSAL_BOUND || descriptor.replay_bound < MIN_TRAVERSAL_BOUND {
        diagnostics.push("traversal resource and replay bounds must be positive".to_string());
    }
    validate_traversal_refs(&descriptor.policy_refs, "traversal policy ref")?;
    validate_traversal_refs(&descriptor.evidence_refs, "traversal evidence ref")?;
    debug_assert!(!descriptor.root_refs.is_empty() || !diagnostics.is_empty());
    debug_assert!(descriptor.order == TRAVERSAL_ORDER_LEXICOGRAPHIC || !diagnostics.is_empty());
    Ok(diagnostics)
}

pub(super) fn validate_inventory_summary(inventory: &LocalInventorySummary) -> molten_node_host::error::Result<()> {
    validate_traversal_refs(&inventory.verified_refs, "inventory verified ref")?;
    validate_traversal_refs(&inventory.chunk_refs, "inventory chunk ref")
}
