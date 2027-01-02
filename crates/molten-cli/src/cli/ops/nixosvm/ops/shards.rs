use super::*;

pub(super) fn run_shard_run(input: super::super::def::ShardRunInput) -> Outcome<()> {
    let topology = crate::app::shared::io::read_preserves_file(&input.topology)?;
    let node_evidence = read_preserves_files(&input.node_evidence)?;
    let node_receipts = read_preserves_files(&input.node_receipts)?;
    let transport_receipts = read_preserves_files(&input.transport_receipts)?;
    let test_run = crate::app::shared::io::read_preserves_file(&input.test_run)?;
    let child_artifacts = read_preserves_files(&input.child_artifacts)?;
    let log_refs = crate::app::shared::io::raw_file_refs(&input.logs)?;
    let shard = molten::machine::evaluate_vm_shard_run(&molten::machine::NixosVmShardRunInput {
        shard_id: &input.shard_id,
        topology_value: &topology,
        node_evidence_values: &node_evidence,
        node_receipt_values: &node_receipts,
        transport_values: &transport_receipts,
        test_run_value: &test_run,
        child_artifact_values: &child_artifacts,
        expected_nodes: &input.expected_nodes,
        diagnostic_log_refs: &log_refs,
        unavailable: input.unavailable,
        caveats: &input.caveats,
    })?;
    let is_written_to_file = crate::app::shared::io::write_optional_preserves(input.out.as_ref(), &shard.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "nixos-vm shard-run ref={} decision={} scope={} diagnostics={}",
            shard.shard_ref,
            shard.decision,
            shard.evidence_scope,
            shard.diagnostics.len()
        ),
    );
    if shard.decision == "pass" {
        debug_assert!(!shard.shard_ref.is_empty());
        debug_assert_eq!(is_written_to_file, input.out.is_some());
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "nixos VM shard denied: {}",
            shard.diagnostics.join(",")
        )))
    }
}

pub(super) fn run_aggregate(input: super::super::def::AggregateInput) -> Outcome<()> {
    let shards = read_preserves_files(&input.shards)?;
    let aggregate = molten::machine::evaluate_vm_aggregate(&molten::machine::NixosVmAggregateInput {
        topology_ref: &input.topology_ref,
        package_ref: &input.package_ref,
        manifest_ref: &input.manifest_ref,
        required_shard_ids: &input.required_shard_ids,
        shard_values: &shards,
        caveats: &input.caveats,
    })?;
    let is_written_to_file = crate::app::shared::io::write_optional_preserves(input.out.as_ref(), &aggregate.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "nixos-vm aggregate ref={} decision={} diagnostics={}",
            aggregate.aggregate_ref,
            aggregate.decision,
            aggregate.diagnostics.len()
        ),
    );
    if aggregate.decision == "pass" {
        debug_assert!(!aggregate.aggregate_ref.is_empty());
        debug_assert_eq!(is_written_to_file, input.out.is_some());
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "nixos VM aggregate denied: {}",
            aggregate.diagnostics.join(",")
        )))
    }
}

pub(super) fn read_preserves_files(paths: &[FilePath]) -> Outcome<Vec<preserves::IOValue>> {
    let mut values = Vec::with_capacity(paths.len());
    for path in paths {
        values.push(crate::app::shared::io::read_preserves_file(path)?);
    }
    Ok(values)
}

pub(super) fn parse_expected_child_receipts(
    items: &[String],
) -> Outcome<Vec<molten::machine::NixosVmExpectedChildReceipt>> {
    let mut receipts = Vec::with_capacity(items.len());
    for item in items {
        let label = ContextLabel("expected child receipt");
        let fields = parse_key_value_fields(item, label)?;
        receipts.push(molten::machine::NixosVmExpectedChildReceipt {
            child_ref: required_key(&fields, "ref", label)?,
            receipt_class: required_any_key(&fields, &["class", "receipt-class"], label.0)?,
            decision: required_key(&fields, "decision", label)?,
            node_id: optional_key(&fields, "node"),
            peer_id: optional_key(&fields, "peer"),
            operation_id: required_any_key_optional(&fields, &["operation", "operation-id"]),
        });
    }
    Ok(receipts)
}

fn parse_single_required_artifact(item: &str) -> Outcome<molten::machine::VmEvidenceManifestRequiredArtifact> {
    let Some((kind, content_ref)) = item.split_once('=') else {
        return Err(molten::failures::Failure::invalid_harness("required artifact must use kind=ref syntax"));
    };
    if kind.trim().is_empty() || content_ref.trim().is_empty() {
        return Err(molten::failures::Failure::invalid_harness("required artifact kind and ref must not be empty"));
    }
    Ok(molten::machine::VmEvidenceManifestRequiredArtifact {
        kind: kind.to_string(),
        content_ref: content_ref.to_string(),
    })
}

pub(super) fn parse_required_artifacts(
    items: &[String],
) -> Outcome<Vec<molten::machine::VmEvidenceManifestRequiredArtifact>> {
    let mut artifacts = Vec::with_capacity(items.len());
    for item in items {
        artifacts.push(parse_single_required_artifact(item)?);
    }
    Ok(artifacts)
}

#[derive(Clone, Copy)]
struct ContextLabel<'a>(&'a str);

fn parse_single_kv_field(pair: &str, label: ContextLabel<'_>) -> Outcome<(String, String)> {
    let label = label.0;
    let Some((key, value)) = pair.split_once('=') else {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "{label} must use comma-separated key=value fields"
        )));
    };
    if key.trim().is_empty() || value.trim().is_empty() {
        return Err(molten::failures::Failure::invalid_harness(format!("{label} key and value must not be empty")));
    }
    Ok((key.to_string(), value.to_string()))
}

fn parse_key_value_fields(item: &str, label: ContextLabel<'_>) -> Outcome<std::collections::BTreeMap<String, String>> {
    const MAX_KV_FIELDS: usize = 64;
    let label_text = label.0;
    let mut fields = std::collections::BTreeMap::new();
    for pair in item.split(',') {
        if fields.len() >= MAX_KV_FIELDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "{label_text} exceeds {MAX_KV_FIELDS} fields bound"
            )));
        }
        let (key, value) = parse_single_kv_field(pair, label)?;
        if fields.contains_key(&key) {
            return Err(molten::failures::Failure::invalid_harness(format!("{label_text} duplicate key {key}")));
        }
        fields.insert(key, value);
    }
    Ok(fields)
}

fn required_key(
    fields: &std::collections::BTreeMap<String, String>,
    key: &str,
    label: ContextLabel<'_>,
) -> Outcome<String> {
    let label = label.0;
    fields
        .get(key)
        .cloned()
        .ok_or_else(|| molten::failures::Failure::invalid_harness(format!("{label} missing required key {key}")))
}

fn required_any_key(
    fields: &std::collections::BTreeMap<String, String>,
    keys: &[&str],
    label: &str,
) -> Outcome<String> {
    required_any_key_optional(fields, keys).ok_or_else(|| {
        molten::failures::Failure::invalid_harness(format!("{label} missing required key {}", keys.join(" or ")))
    })
}

fn required_any_key_optional(fields: &std::collections::BTreeMap<String, String>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| fields.get(*key).cloned())
}

fn optional_key(fields: &std::collections::BTreeMap<String, String>, key: &str) -> Option<String> {
    fields.get(key).cloned()
}

pub(super) fn manifest_path(root: Option<&FilePath>, path: &std::path::Path) -> String {
    if let Some(root) = root
        && let Ok(relative) = path.strip_prefix(root)
    {
        return relative.display().to_string();
    }
    path.display().to_string()
}

pub(super) fn run_show(artifact: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    let reference = molten::codec::canonical_hash(&value)?;
    let rendered = molten::codec::to_text(&value)?;
    let kind = super::super::io::kind(&rendered);
    println!("nixos-vm {kind} ref={reference} path={}", artifact.display());
    Ok(())
}
