use super::super::*;

pub(in super::super) struct FaultDescriptors<'a> {
    pub(in super::super) values: &'a [ParsedFaultDescriptor],
    pub(in super::super) refs: &'a [String],
}

pub(in super::super) fn fault_diagnostics(
    topology: &ParsedTopology,
    topology_ref: &str,
    descriptors: &FaultDescriptors<'_>,
    receipts: &[ParsedFaultReceipt],
    input: &NixosVmFaultEvidenceInput<'_>,
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    push_if(&mut diagnostics, descriptors.values.is_empty(), "vm-fault-missing-descriptors")?;
    push_if(&mut diagnostics, receipts.is_empty(), "vm-fault-missing-receipts")?;
    let topology_nodes = topology.nodes.iter().map(String::as_str).collect::<OrderedSet<_>>();
    for descriptor in descriptors.values {
        push_if(&mut diagnostics, descriptor.id.trim().is_empty(), "vm-fault-descriptor-missing-id")?;
        push_if(&mut diagnostics, descriptor.topology_ref != topology_ref, "vm-fault-descriptor-topology-mismatch")?;
        push_if(
            &mut diagnostics,
            !topology_nodes.contains(descriptor.target_node.as_str()),
            "vm-fault-descriptor-target-outside-topology",
        )?;
        push_if(
            &mut diagnostics,
            descriptor.duration_millis < VM_FAULT_MIN_DURATION_MILLIS,
            "vm-fault-descriptor-unbounded-duration",
        )?;
        push_if(&mut diagnostics, descriptor.caveats.is_empty(), "vm-fault-descriptor-missing-caveats")?;
    }
    diagnostics.extend(receipt_diagnostics(receipts, descriptors, topology, input)?);
    debug_assert_eq!(descriptors.values.len(), descriptors.refs.len());
    debug_assert!(!topology_ref.is_empty());
    Ok(diagnostics)
}

pub(in super::super) fn parse_topology(value: &IoValue) -> Result<ParsedTopology> {
    let topology = simple_record(value, "nixos-vm-topology-v1", TOPOLOGY_ARITY)?;
    require_schema(&topology[TOPOLOGY_SCHEMA_INDEX], crate::codec::NIXOS_VM_TOPOLOGY_SCHEMA, FieldCtx("topology"))?;
    let nodes = node_names(&topology[TOPOLOGY_NODES_INDEX])?;
    let package = simple_field_record(&topology[TOPOLOGY_PACKAGE_INDEX], "package", FieldCtx("topology package"))?;
    let package_record = value_to_iovalue(&package[0]);
    let molten_package = simple_record(&package_record, "molten-package", 2)?;
    let package_ref = required_record_string(&molten_package[0], "ref", FieldCtx("topology package ref"))?;
    let package_path = required_record_string(&molten_package[1], "path", FieldCtx("topology package path"))?;
    let network = required_record_string(&topology[TOPOLOGY_NETWORK_INDEX], "network", FieldCtx("topology network"))?;
    let caveats =
        required_string_sequence_record(&topology[TOPOLOGY_CAVEATS_INDEX], "caveats", FieldCtx("topology caveats"))?;
    debug_assert_eq!(topology.fields_iter().count(), TOPOLOGY_ARITY);
    debug_assert!(!nodes.is_empty());
    Ok(ParsedTopology {
        nodes,
        package_ref,
        package_path,
        network,
        caveats,
    })
}

pub(in super::super) fn parse_node_evidence_values(values: &[IoValue]) -> Result<Vec<ParsedNodeEvidence>> {
    if values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM node evidence count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            values.len()
        )));
    }
    let mut output = Vec::with_capacity(values.len());
    for value in values {
        output.push(parse_node_evidence(value)?);
    }
    Ok(output)
}

pub(in super::super) fn parse_node_evidence(value: &IoValue) -> Result<ParsedNodeEvidence> {
    let node = simple_record(value, "nixos-vm-node-evidence-v1", NODE_EVIDENCE_ARITY)?;
    require_schema(&node[NODE_SCHEMA_INDEX], crate::codec::NIXOS_VM_NODE_EVIDENCE_SCHEMA, FieldCtx("node evidence"))?;
    debug_assert_eq!(node.fields_iter().count(), NODE_EVIDENCE_ARITY);
    debug_assert!(NODE_LOGS_INDEX < node.fields_iter().count());
    Ok(ParsedNodeEvidence {
        node: required_record_string(&node[NODE_NAME_INDEX], "node", FieldCtx("node evidence node"))?,
        state_root: required_record_string(
            &node[NODE_STATE_ROOT_INDEX],
            "state-root",
            FieldCtx("node evidence state root"),
        )?,
        identity_ref: optional_record_ref(&node[NODE_IDENTITY_INDEX], "identity-receipt", FieldCtx("node identity"))?,
        startup_ref: required_record_ref(&node[NODE_STARTUP_INDEX], "startup-receipt", FieldCtx("node startup"))?,
        health_ref: required_record_ref(&node[NODE_HEALTH_INDEX], "health-receipt", FieldCtx("node health"))?,
        control_loop_ref: required_record_ref(
            &node[NODE_CONTROL_LOOP_INDEX],
            "control-loop-receipt",
            FieldCtx("node control loop"),
        )?,
        heartbeat_ref: required_record_ref(
            &node[NODE_HEARTBEAT_INDEX],
            "heartbeat-receipt",
            FieldCtx("node heartbeat"),
        )?,
        log_refs: required_ref_sequence_record(&node[NODE_LOGS_INDEX], "logs", FieldCtx("node logs"))?,
    })
}

/// `<label <some "ref">>` or `<label <none>>`.
pub(in super::super) fn optional_record_ref(
    value: &Value<IoValue>,
    label: &str,
    context: FieldCtx<'_>,
) -> Result<Option<String>> {
    let record = simple_field_record(value, label, context)?;
    let inner = value_to_iovalue(&record[0]);
    if inner.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let reference = required_record_string(&record[0], "some", context)?;
    crate::codec::validate_content_ref(&reference)?;
    Ok(Some(reference))
}

pub(in super::super) fn parse_test_run(value: &IoValue) -> Result<ParsedTestRun> {
    let run = simple_record(value, "nixos-vm-test-run-v1", TEST_RUN_ARITY)?;
    require_schema(&run[TEST_RUN_SCHEMA_INDEX], crate::codec::NIXOS_VM_TEST_RUN_SCHEMA, FieldCtx("test run"))?;
    debug_assert_eq!(run.fields_iter().count(), TEST_RUN_ARITY);
    debug_assert!(TEST_RUN_CAVEATS_INDEX < run.fields_iter().count());
    Ok(ParsedTestRun {
        decision: required_record_string(&run[TEST_RUN_DECISION_INDEX], "decision", FieldCtx("test run decision"))?,
        topology_ref: required_record_ref(&run[TEST_RUN_TOPOLOGY_INDEX], "topology", FieldCtx("test run topology"))?,
        node_evidence_refs: required_ref_sequence_record(
            &run[TEST_RUN_NODE_EVIDENCE_INDEX],
            "node-evidence",
            FieldCtx("test run nodes"),
        )?,
        child_refs: required_ref_sequence_record(
            &run[TEST_RUN_CHILDREN_INDEX],
            "child-workflows",
            FieldCtx("test run children"),
        )?,
        replay_status: required_record_string(
            &run[TEST_RUN_REPLAY_INDEX],
            "replay-status",
            FieldCtx("test run replay status"),
        )?,
        log_refs: required_ref_sequence_record(&run[TEST_RUN_LOGS_INDEX], "logs", FieldCtx("test run logs"))?,
        caveats: required_string_sequence_record(
            &run[TEST_RUN_CAVEATS_INDEX],
            "caveats",
            FieldCtx("test run caveats"),
        )?,
    })
}

pub(in super::super) fn parse_child_receipts(values: &[IoValue]) -> Result<Vec<ParsedChildReceipt>> {
    if values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM child artifact count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            values.len()
        )));
    }
    let mut receipts = Vec::with_capacity(values.len());
    let mut refs = OrderedSet::new();
    for value in values {
        let receipt = parse_child_receipt(value)?;
        if !refs.insert(receipt.child_ref.clone()) {
            return Err(Failure::invalid_harness(format!("duplicate VM child artifact ref {}", receipt.child_ref)));
        }
        receipts.push(receipt);
    }
    Ok(receipts)
}

pub(in super::super) fn parse_child_receipt(value: &IoValue) -> Result<ParsedChildReceipt> {
    let child_ref = crate::codec::canonical_hash(value)?;
    let receipt_class = child_receipt_class(value).to_string();
    let decision = child_receipt_decision(value).unwrap_or_else(|| UNKNOWN_CHILD_DECISION.to_string());
    Ok(ParsedChildReceipt {
        child_ref,
        receipt_class,
        decision,
        node_id: None,
        peer_id: None,
        operation_id: child_receipt_operation_id(value),
    })
}

pub(in super::super) fn child_receipt_class(value: &IoValue) -> &'static str {
    for record_label in CHILD_RECEIPT_CLASSES {
        if value.collect_simple_record(record_label, None).is_some() {
            return record_label;
        }
    }
    crate::journal::artifact_kind(value)
}

pub(in super::super) fn child_receipt_decision(value: &IoValue) -> Option<String> {
    if let Ok(run) = simple_record(value, "nixos-vm-test-run-v1", TEST_RUN_ARITY) {
        return required_record_string(&run[TEST_RUN_DECISION_INDEX], "decision", FieldCtx("test run decision")).ok();
    }
    if let Ok(receipt) = simple_record(value, "nixos-vm-fault-receipt-v1", FAULT_RECEIPT_ARITY) {
        return required_record_string(
            &receipt[FAULT_RECEIPT_DECISION_INDEX],
            "decision",
            FieldCtx("fault receipt decision"),
        )
        .ok();
    }
    if let Ok(shard) = simple_record(value, "nixos-vm-shard-run-v1", SHARD_RUN_ARITY) {
        return required_record_string(&shard[SHARD_RUN_DECISION_INDEX], "decision", FieldCtx("shard run decision"))
            .ok();
    }
    if let Ok(aggregate) = simple_record(value, "nixos-vm-multinode-aggregate-v1", AGGREGATE_ARITY) {
        return required_record_string(
            &aggregate[AGGREGATE_DECISION_INDEX],
            "decision",
            FieldCtx("aggregate decision"),
        )
        .ok();
    }
    debug_assert!(simple_record(value, "nixos-vm-test-run-v1", TEST_RUN_ARITY).is_err());
    debug_assert!(simple_record(value, "nixos-vm-shard-run-v1", SHARD_RUN_ARITY).is_err());
    None
}

pub(in super::super) fn child_receipt_operation_id(value: &IoValue) -> Option<String> {
    if let Ok(receipt) = simple_record(value, "nixos-vm-fault-receipt-v1", FAULT_RECEIPT_ARITY) {
        return required_record_string(
            &receipt[FAULT_RECEIPT_DESCRIPTOR_INDEX],
            "descriptor",
            FieldCtx("fault descriptor"),
        )
        .ok();
    }
    None
}

pub(in super::super) fn parse_fault_descriptors(values: &[IoValue]) -> Result<Vec<ParsedFaultDescriptor>> {
    if values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM fault descriptor count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            values.len()
        )));
    }
    let mut output = Vec::with_capacity(values.len());
    for value in values {
        output.push(parse_fault_descriptor(value)?);
    }
    Ok(output)
}

pub(in super::super) fn parse_fault_descriptor(value: &IoValue) -> Result<ParsedFaultDescriptor> {
    let descriptor = simple_record(value, "nixos-vm-fault-descriptor-v1", FAULT_DESCRIPTOR_ARITY)?;
    require_schema(
        &descriptor[FAULT_DESCRIPTOR_SCHEMA_INDEX],
        VM_FAULT_DESCRIPTOR_SCHEMA,
        FieldCtx("fault descriptor"),
    )?;
    debug_assert_eq!(descriptor.fields_iter().count(), FAULT_DESCRIPTOR_ARITY);
    debug_assert!(FAULT_DESCRIPTOR_CAVEATS_INDEX < descriptor.fields_iter().count());
    Ok(ParsedFaultDescriptor {
        id: required_record_string(&descriptor[FAULT_DESCRIPTOR_ID_INDEX], "id", FieldCtx("fault descriptor id"))?,
        topology_ref: required_record_ref(
            &descriptor[FAULT_DESCRIPTOR_TOPOLOGY_INDEX],
            "topology",
            FieldCtx("fault descriptor topology"),
        )?,
        target_node: required_record_string(
            &descriptor[FAULT_DESCRIPTOR_TARGET_NODE_INDEX],
            "target-node",
            FieldCtx("fault descriptor target node"),
        )?,
        fault_kind: required_record_string(
            &descriptor[FAULT_DESCRIPTOR_KIND_INDEX],
            "fault-kind",
            FieldCtx("fault descriptor kind"),
        )?,
        command_profile: required_record_string(
            &descriptor[6],
            "command-profile",
            FieldCtx("fault descriptor command profile"),
        )?,
        expected_outcome: required_record_string(
            &descriptor[FAULT_DESCRIPTOR_EXPECTED_INDEX],
            "expected-outcome",
            FieldCtx("fault descriptor expected outcome"),
        )?,
        duration_millis: required_record_u64(
            &descriptor[FAULT_DESCRIPTOR_DURATION_INDEX],
            "duration-millis",
            FieldCtx("fault descriptor duration"),
        )?,
        caveats: required_string_sequence_record(
            &descriptor[FAULT_DESCRIPTOR_CAVEATS_INDEX],
            "caveats",
            FieldCtx("fault descriptor caveats"),
        )?,
    })
}
