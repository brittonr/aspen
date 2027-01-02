use super::*;

pub fn vm_fault_receipt_value(input: &NixosVmFaultReceiptInput<'_>) -> Result<IoValue> {
    validate_decision(input.decision)?;
    validate_content_ref(input.descriptor_ref)?;
    validate_host_support(input.host_support)?;
    validate_ref_slice("fault pre", input.pre_fault_refs)?;
    validate_ref_slice("fault injection", input.injection_refs)?;
    validate_ref_slice("fault child", input.child_refs)?;
    validate_ref_slice("fault post", input.post_fault_refs)?;
    validate_text_field(FieldName("fault replay status"), input.replay_status)?;
    validate_ref_slice("fault log", input.log_refs)?;
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.descriptor_ref.is_empty());
    Ok(record("nixos-vm-fault-receipt-v1", vec![
        string(NIXOS_VM_FAULT_RECEIPT_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("descriptor", vec![string(input.descriptor_ref)]),
        record("host-support", vec![string(input.host_support)]),
        record("pre-fault", vec![sequence(ref_values(input.pre_fault_refs)?)]),
        record("injection", vec![sequence(ref_values(input.injection_refs)?)]),
        record("children", vec![sequence(ref_values(input.child_refs)?)]),
        record("post-fault", vec![sequence(ref_values(input.post_fault_refs)?)]),
        record("replay-status", vec![string(input.replay_status)]),
        record("diagnostics", vec![sequence(string_values(
            "fault diagnostic",
            input.diagnostics,
            MAX_VM_TEXT_FIELDS,
        )?)]),
        record("logs", vec![sequence(ref_values(input.log_refs)?)]),
        record("caveats", vec![sequence(string_values(
            "fault receipt caveat",
            input.caveats,
            MAX_VM_TEXT_FIELDS,
        )?)]),
        record("checks", vec![sequence(vec![
            check_value("canonical-fault-descriptor-bound", CheckState("pass")),
            check_value("unsupported-is-not-pass-evidence", CheckState("pass")),
            check_value("logs-diagnostic-only", CheckState("pass")),
            check_value("vm-fault-does-not-grant-authority", CheckState("pass")),
        ])]),
    ]))
}

pub fn network_control_probe_value(input: &NixosVmNetworkControlProbeInput<'_>) -> Result<IoValue> {
    validate_text_field(FieldName("network-control backend"), input.backend)?;
    validate_text_field(FieldName("network-control target link"), input.target_link)?;
    validate_content_ref(input.topology_ref)?;
    validate_host_support(input.host_support)?;
    validate_text_field(FieldName("network-control cleanup strategy"), input.cleanup_strategy)?;
    debug_assert!(!input.backend.is_empty());
    debug_assert!(!input.topology_ref.is_empty());
    Ok(record("nixos-vm-network-control-probe-v1", vec![
        string(NIXOS_VM_NETWORK_CONTROL_PROBE_SCHEMA),
        record("backend", vec![string(input.backend)]),
        record("target-link", vec![string(input.target_link)]),
        record("topology", vec![string(input.topology_ref)]),
        record("host-support", vec![string(input.host_support)]),
        record("cleanup-strategy", vec![string(input.cleanup_strategy)]),
        record("diagnostics", vec![sequence(string_values(
            "network-control diagnostic",
            input.diagnostics,
            MAX_VM_TEXT_FIELDS,
        )?)]),
        record("caveats", vec![sequence(string_values(
            "network-control caveat",
            input.caveats,
            MAX_VM_TEXT_FIELDS,
        )?)]),
        record("checks", vec![sequence(vec![
            check_value("backend-explicit", CheckState("pass")),
            check_value("cleanup-strategy-explicit", CheckState("pass")),
            check_value("unavailable-is-not-pass-evidence", CheckState("pass")),
        ])]),
    ]))
}

pub(super) fn validate_nodes(nodes: &[String]) -> Result<()> {
    if nodes.is_empty() {
        return Err(Failure::invalid_harness("nixos VM topology requires at least one node"));
    }
    if nodes.len() > MAX_VM_NODES {
        return Err(Failure::invalid_harness(format!(
            "nixos VM topology node count {} exceeds bound {MAX_VM_NODES}",
            nodes.len()
        )));
    }
    let mut seen = std::collections::BTreeSet::new();
    for node in nodes {
        validate_text_field(FieldName("node"), node)?;
        if !seen.insert(node.as_str()) {
            return Err(Failure::invalid_harness(format!("duplicate nixos VM node {node}")));
        }
    }
    Ok(())
}

pub(super) struct FieldName<'a>(pub(super) &'a str);

pub(super) fn validate_text_field(label: FieldName<'_>, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(Failure::invalid_harness(format!("nixos VM {} must not be empty", label.0)));
    }
    Ok(())
}

pub(super) fn validate_optional_text(label: &str, value: Option<&str>) -> Result<()> {
    if let Some(value) = value {
        validate_text_field(FieldName(label), value)?;
    }
    Ok(())
}
