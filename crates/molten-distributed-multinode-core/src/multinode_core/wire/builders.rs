use super::*;

pub(crate) fn topology_link_values(links: &[TopologyLink]) -> Vec<IoValue> {
    links
        .iter()
        .map(|link_item| {
            record("link", vec![
                record("from", vec![string(&link_item.from)]),
                record("to", vec![string(&link_item.to)]),
                record("topic", vec![string(&link_item.topic)]),
            ])
        })
        .collect()
}

pub(crate) fn node_summary_values(summaries: &[NodeSummary]) -> Vec<IoValue> {
    summaries
        .iter()
        .map(|summary| {
            record("node-summary", vec![
                record("node", vec![string(&summary.node_id)]),
                record("topology", vec![string(&summary.topology_ref)]),
                record("scenario-fixture", vec![string(&summary.scenario_fixture_ref)]),
                record("receipts", vec![refs_sequence(&summary.receipt_refs)]),
                record("queue", vec![string(&summary.queue_ref)]),
                record("ledger", vec![string(&summary.ledger_ref)]),
                record("dispatch", vec![string(&summary.dispatch_ref)]),
                record("ack", vec![string(&summary.ack_ref)]),
                record("protocol", vec![string(&summary.protocol_ref)]),
                record("commits", vec![sequence(semantic_commit_values(&summary.semantic_commits))]),
                record("logs", vec![refs_sequence(&summary.diagnostic_log_refs)]),
            ])
        })
        .collect()
}

pub(crate) fn semantic_commit_values(commits: &[SemanticCommitEvidence]) -> Vec<IoValue> {
    commits
        .iter()
        .map(|commit| {
            record("commit", vec![
                record("operation", vec![string(&commit.operation_id)]),
                record("ref", vec![string(&commit.commit_ref)]),
            ])
        })
        .collect()
}

pub(crate) fn equality_class_values(classes: &[ReconciliationEqualityClass]) -> Vec<IoValue> {
    classes
        .iter()
        .map(|class| {
            record("equality", vec![
                record("name", vec![string(&class.name)]),
                record("refs", vec![refs_sequence(&class.refs)]),
                record("variance", vec![optional_ref_value(class.variance_ref.as_deref())]),
            ])
        })
        .collect()
}

pub(crate) fn local_process_node_values(nodes: &[LocalProcessNodePlan]) -> Vec<IoValue> {
    nodes
        .iter()
        .map(|node| {
            record("node", vec![
                record("id", vec![string(&node.node_id)]),
                record("state-root", vec![string(&node.state_root_handle)]),
                record("transport", vec![string(&node.transport_handle)]),
            ])
        })
        .collect()
}

pub(crate) struct RoleSpec<'a> {
    pub(crate) node_id: &'a str,
    pub(crate) role: &'a str,
    pub(crate) membership: &'a str,
}

pub(crate) fn role(spec: RoleSpec<'_>) -> TopologyRole {
    TopologyRole {
        node_id: spec.node_id.to_string(),
        role: spec.role.to_string(),
        membership: spec.membership.to_string(),
    }
}

pub(crate) struct LinkSpec<'a> {
    pub(crate) from: &'a str,
    pub(crate) to: &'a str,
    pub(crate) topic: &'a str,
}

pub(crate) fn link(spec: LinkSpec<'_>) -> TopologyLink {
    TopologyLink {
        from: spec.from.to_string(),
        to: spec.to.to_string(),
        topic: spec.topic.to_string(),
    }
}

pub(crate) fn field(label: &str) -> molten_preserves_shell::FieldLabel<'_> {
    molten_preserves_shell::FieldLabel(label)
}

pub(crate) fn live_transport_refs(input: &LiveTransportVmEvidenceInput) -> Vec<String> {
    vec![
        input.ticket_ref.clone(),
        input.peer_admission_ref.clone(),
        input.authority_ref.clone(),
        input.send_ref.clone(),
        input.receive_ref.clone(),
        input.ingress_ref.clone(),
        input.queue_ref.clone(),
        input.dispatch_ref.clone(),
        input.reconcile_ref.clone(),
        input.ack_ref.clone(),
        input.protocol_gate_ref.clone(),
    ]
}

pub(crate) fn collect_required_text_diagnostic(
    label: molten_preserves_shell::FieldLabel<'_>,
    value: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> Result<()> {
    if value.trim().is_empty() {
        push_diagnostic(diagnostics, format!("missing-{}", label.0))?;
    }
    Ok(())
}

pub(crate) fn collect_invalid_ref_diagnostics(
    label: &str,
    refs: &[String],
    diagnostics: &mut impl DiagnosticSink,
) -> Result<()> {
    crate::ensure_count_at_most(refs.len(), crate::MaxCount(MAX_MULTINODE_ITEMS), label)?;
    for reference in refs {
        if molten_preserves_shell::validate_content_ref(reference).is_err() {
            push_diagnostic(diagnostics, format!("invalid-{label}-ref"))?;
        }
    }
    Ok(())
}

pub(crate) fn collect_invalid_optional_ref_diagnostics(
    label: &str,
    reference: Option<&str>,
    diagnostics: &mut impl DiagnosticSink,
) -> Result<()> {
    if let Some(reference) = reference
        && molten_preserves_shell::validate_content_ref(reference).is_err()
    {
        push_diagnostic(diagnostics, format!("invalid-{label}-ref"))?;
    }
    Ok(())
}

pub(crate) fn push_if(diagnostics: &mut impl DiagnosticSink, condition: bool, diagnostic: &'static str) -> Result<()> {
    if condition {
        push_diagnostic(diagnostics, diagnostic.to_string())?;
    }
    Ok(())
}

pub(crate) fn push_diagnostic(diagnostics: &mut impl DiagnosticSink, diagnostic: String) -> Result<()> {
    diagnostics.push_bounded(diagnostic)
}

pub(crate) trait DiagnosticSink {
    fn push_bounded(&mut self, diagnostic: String) -> Result<()>;
}

impl DiagnosticSink for Vec<String> {
    fn push_bounded(&mut self, diagnostic: String) -> Result<()> {
        if self.len() >= MAX_MULTINODE_ITEMS {
            return Err(Failure::invalid_harness("multinode diagnostics exceeded bound"));
        }
        self.push(diagnostic);
        Ok(())
    }
}

pub(crate) fn decision_from_diagnostics(diagnostics: &[String]) -> &'static str {
    if diagnostics.is_empty() {
        PASS_DECISION
    } else {
        DENY_DECISION
    }
}

pub(crate) fn status(condition: bool) -> &'static str {
    if condition { PASS_DECISION } else { DENY_DECISION }
}

pub(crate) fn content_ref_from_text(value: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(value.as_bytes())
}

pub(crate) fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

pub(crate) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(crate) fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

pub(crate) fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

pub(crate) fn bool_value(value: bool) -> IoValue {
    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(value))
}

pub(crate) fn refs_sequence(refs: &[String]) -> IoValue {
    molten_preserves_shell::refs_sequence(refs)
}

pub(crate) fn strings_sequence(values: &[String]) -> IoValue {
    molten_preserves_shell::refs_sequence(values)
}

pub(crate) fn optional_ref_value(reference: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_ref_value(reference)
}

pub(crate) fn checks_value(checks: &[(&str, &str)]) -> IoValue {
    molten_preserves_shell::checks_value(checks)
}
