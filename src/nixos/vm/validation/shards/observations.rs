use super::super::*;

pub(in super::super) const NODE_IDENTITY_LABEL: &str = "node-identity-receipt-v1";
pub(in super::super) const NODE_IDENTITY_ARITY: usize = 12;
pub(in super::super) const NODE_IDENTITY_DECISION_INDEX: usize = 2;
pub(in super::super) const NODE_IDENTITY_NODE_INDEX: usize = 3;
pub(in super::super) const NODE_CONTROL_LOOP_LABEL: &str = "node-control-loop-receipt-v1";
pub(in super::super) const NODE_CONTROL_LOOP_ARITY: usize = 11;
pub(in super::super) const NODE_HEARTBEAT_LABEL: &str = "node-control-heartbeat-receipt-v1";
pub(in super::super) const NODE_HEARTBEAT_ARITY: usize = 9;
/// Stands in for an identity that no canonical identity receipt established.
pub(in super::super) const UNOBSERVED_NODE_IDENTITY: &str = "unobserved";

/// One node's identity bound to the lifecycle receipts that only it may contribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct NodeObservation {
    pub(in super::super) node: String,
    pub(in super::super) node_id: String,
    pub(in super::super) identity_ref: String,
    pub(in super::super) startup_ref: String,
    pub(in super::super) health_ref: String,
    pub(in super::super) control_loop_ref: String,
    pub(in super::super) heartbeat_ref: String,
}

// r[impl molten.evidence_gates.vm_shard_derived_decision_only]
/// Verifies every node's identity-to-startup binding and lifecycle receipts, and denies any
/// identity or lifecycle receipt that more than one node evidence record claims.
pub(in super::super) fn observe_nodes(
    nodes: &[ParsedNodeEvidence],
    receipt_values: &[IoValue],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Vec<NodeObservation>> {
    if receipt_values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness("VM shard node receipt count exceeds bound"));
    }
    let receipts = receipt_values
        .iter()
        .map(|value| Ok((crate::codec::canonical_hash(value)?, value)))
        .collect::<Result<OrderedMap<_, _>>>()?;
    if nodes.is_empty() {
        push_diagnostic(diagnostics, "vm-shard-missing-node-evidence".to_string())?;
    }
    let unobserved_identity = UNOBSERVED_NODE_IDENTITY.to_string();
    let mut observations = Vec::with_capacity(nodes.len());
    for node in nodes {
        let node_id = node_identity_diagnostics(node, &receipts, diagnostics)?;
        node_startup_diagnostics(node, &receipts, diagnostics)?;
        node_control_diagnostics(node, &receipts, diagnostics)?;
        observations.push(NodeObservation {
            node: node.node.clone(),
            node_id,
            identity_ref: node.identity_ref.clone().unwrap_or_else(|| unobserved_identity.clone()),
            startup_ref: node.startup_ref.clone(),
            health_ref: node.health_ref.clone(),
            control_loop_ref: node.control_loop_ref.clone(),
            heartbeat_ref: node.heartbeat_ref.clone(),
        });
    }
    reused_observation_diagnostics(&observations, diagnostics)?;
    debug_assert_eq!(observations.len(), nodes.len());
    debug_assert!(receipts.len() <= receipt_values.len());
    Ok(observations)
}

/// The node id a passing canonical identity receipt establishes, which the startup must bind.
pub(in super::super) fn node_identity_diagnostics(
    node: &ParsedNodeEvidence,
    receipts: &OrderedMap<String, &IoValue>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<String> {
    let name = &node.node;
    let Some(identity_ref) = node.identity_ref.as_ref() else {
        push_diagnostic(diagnostics, format!("vm-shard-node-identity-unobserved:{name}"))?;
        return Ok(UNOBSERVED_NODE_IDENTITY.to_string());
    };
    let Some(identity) = receipts.get(identity_ref).and_then(|value| parse_identity_receipt(value)) else {
        let kind = if receipts.contains_key(identity_ref) {
            "not-canonical"
        } else {
            "unobserved"
        };
        push_diagnostic(diagnostics, format!("vm-shard-node-identity-{kind}:{name}"))?;
        return Ok(UNOBSERVED_NODE_IDENTITY.to_string());
    };
    push_if_named(diagnostics, identity.decision != "pass", "vm-shard-node-identity-not-pass", NodeName(name))?;
    let startup = receipts
        .get(&node.startup_ref)
        .and_then(|value| crate::kernel::parse_node_startup_receipt(value).ok());
    let is_bound = startup.is_some_and(|startup| startup.identity_receipt_ref == *identity_ref);
    push_if_named(diagnostics, !is_bound, "vm-shard-node-identity-startup-mismatch", NodeName(name))?;
    debug_assert!(!name.is_empty());
    debug_assert!(!identity_ref.is_empty());
    Ok(identity.node_id)
}

pub(in super::super) struct ParsedIdentity {
    pub(in super::super) decision: String,
    pub(in super::super) node_id: String,
}

pub(in super::super) fn parse_identity_receipt(value: &IoValue) -> Option<ParsedIdentity> {
    let fields = simple_record(value, NODE_IDENTITY_LABEL, NODE_IDENTITY_ARITY).ok()?;
    require_schema(&fields[0], crate::codec::NODE_IDENTITY_RECEIPT_SCHEMA, FieldCtx("node identity receipt")).ok()?;
    Some(ParsedIdentity {
        decision: required_record_string(
            &fields[NODE_IDENTITY_DECISION_INDEX],
            "decision",
            FieldCtx("identity decision"),
        )
        .ok()?,
        node_id: required_record_string(&fields[NODE_IDENTITY_NODE_INDEX], "node", FieldCtx("identity node")).ok()?,
    })
}

pub(in super::super) fn node_startup_diagnostics(
    node: &ParsedNodeEvidence,
    receipts: &OrderedMap<String, &IoValue>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    let name = &node.node;
    match receipts.get(&node.startup_ref).map(|value| crate::kernel::parse_node_startup_receipt(value)) {
        None => push_diagnostic(diagnostics, format!("vm-shard-node-startup-unobserved:{name}"))?,
        Some(Err(_)) => push_diagnostic(diagnostics, format!("vm-shard-node-startup-not-canonical:{name}"))?,
        Some(Ok(startup)) => {
            push_if_named(diagnostics, startup.decision != "pass", "vm-shard-node-startup-not-pass", NodeName(name))?;
            let is_source_admitted =
                !startup.source_gate_receipt_refs.is_empty() && !startup.source_gate_validation_refs.is_empty();
            push_if_named(
                diagnostics,
                !is_source_admitted,
                "vm-shard-node-startup-without-source-gate",
                NodeName(name),
            )?;
        }
    }
    match receipts.get(&node.health_ref).map(|value| crate::kernel::parse_node_health_receipt(value)) {
        None => push_diagnostic(diagnostics, format!("vm-shard-node-health-unobserved:{name}"))?,
        Some(Err(_)) => push_diagnostic(diagnostics, format!("vm-shard-node-health-not-canonical:{name}"))?,
        Some(Ok(health)) => {
            push_if_named(diagnostics, health.decision != "pass", "vm-shard-node-health-not-pass", NodeName(name))?;
            let is_mismatched = health.startup_receipt_ref != node.startup_ref;
            push_if_named(diagnostics, is_mismatched, "vm-shard-node-health-startup-mismatch", NodeName(name))?;
        }
    }
    debug_assert!(!name.is_empty());
    debug_assert!(!node.startup_ref.is_empty());
    Ok(())
}

pub(in super::super) fn node_control_diagnostics(
    node: &ParsedNodeEvidence,
    receipts: &OrderedMap<String, &IoValue>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    for (reference, label, arity, kind) in [
        (&node.control_loop_ref, NODE_CONTROL_LOOP_LABEL, NODE_CONTROL_LOOP_ARITY, "control-loop"),
        (&node.heartbeat_ref, NODE_HEARTBEAT_LABEL, NODE_HEARTBEAT_ARITY, "heartbeat"),
    ] {
        let Some(value) = receipts.get(reference) else {
            push_diagnostic(diagnostics, format!("vm-shard-node-{kind}-unobserved:{}", node.node))?;
            continue;
        };
        let Ok(fields) = simple_record(value, label, arity) else {
            push_diagnostic(diagnostics, format!("vm-shard-node-{kind}-not-canonical:{}", node.node))?;
            continue;
        };
        let decision = required_record_string(&fields[1], "decision", FieldCtx("node control receipt decision"))?;
        let startup = required_record_string(&fields[2], "startup", FieldCtx("node control receipt startup"))?;
        if decision != "pass" {
            push_diagnostic(diagnostics, format!("vm-shard-node-{kind}-not-pass:{}", node.node))?;
        }
        if startup != node.startup_ref {
            push_diagnostic(diagnostics, format!("vm-shard-node-{kind}-startup-mismatch:{}", node.node))?;
        }
    }
    debug_assert!(!node.control_loop_ref.is_empty());
    debug_assert!(!node.heartbeat_ref.is_empty());
    Ok(())
}

/// One node evidence record per node: a name, node id, identity or lifecycle receipt that two
/// records share would count one node twice.
pub(in super::super) fn reused_observation_diagnostics(
    observations: &[NodeObservation],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    let mut names = OrderedSet::new();
    let mut node_ids = OrderedSet::new();
    let mut receipt_owners = OrderedMap::new();
    for observation in observations {
        if !names.insert(observation.node.as_str()) {
            push_diagnostic(diagnostics, format!("vm-shard-node-name-reused:{}", observation.node))?;
        }
        let is_identified = observation.node_id != UNOBSERVED_NODE_IDENTITY;
        if is_identified && !node_ids.insert(observation.node_id.as_str()) {
            push_diagnostic(diagnostics, format!("vm-shard-node-identity-reused:{}", observation.node_id))?;
        }
        for (kind, reference) in observation_receipts(observation) {
            if reference == UNOBSERVED_NODE_IDENTITY {
                continue;
            }
            if let Some(owner) = receipt_owners.insert(reference, observation.node.as_str()) {
                push_diagnostic(
                    diagnostics,
                    format!("vm-shard-node-receipt-reused:{kind}:{owner}:{}", observation.node),
                )?;
            }
        }
    }
    debug_assert!(names.len() <= observations.len());
    debug_assert!(node_ids.len() <= observations.len());
    Ok(())
}

pub(in super::super) fn observation_receipts(observation: &NodeObservation) -> [(&'static str, &str); 5] {
    [
        ("identity", observation.identity_ref.as_str()),
        ("startup", observation.startup_ref.as_str()),
        ("health", observation.health_ref.as_str()),
        ("control-loop", observation.control_loop_ref.as_str()),
        ("heartbeat", observation.heartbeat_ref.as_str()),
    ]
}

pub(in super::super) struct NodeName<'a>(pub(in super::super) &'a str);

pub(in super::super) fn push_if_named(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    condition: bool,
    diagnostic: &str,
    node: NodeName<'_>,
) -> Result<()> {
    if condition {
        push_diagnostic(diagnostics, format!("{diagnostic}:{}", node.0))?;
    }
    Ok(())
}
