use super::*;

pub(crate) fn validate_commands(topology: &Topology, commands: &[SimulationCommand]) -> Result<()> {
    if commands.is_empty() {
        return Err(Failure::invalid_harness("distributed simulation requires commands"));
    }
    crate::ensure_count_at_most(commands.len(), crate::MaxCount(MAX_DISTRIBUTED_COMMANDS), "distributed commands")?;
    let peers = topology.peers.iter().map(|peer| peer.id.as_str()).collect::<OrderedSet<_>>();
    for command in commands {
        validate_text(field("simulation operation"), &command.operation_id)?;
        if !peers.contains(command.from_peer.as_str()) || !peers.contains(command.to_peer.as_str()) {
            return Err(Failure::invalid_harness(format!(
                "simulation command {} references peer outside topology",
                command.operation_id
            )));
        }
        validate_ref(&command.payload_ref, field("simulation payload"))?;
        validate_ref(&command.commit_ref, field("simulation commit"))?;
        validate_optional_ref(command.authority_ref.as_deref(), "simulation authority")?;
        validate_optional_ref(command.policy_ref.as_deref(), "simulation policy")?;
        validate_optional_ref(command.resource_ref.as_deref(), "simulation resource")?;
        validate_optional_ref(command.transport_ref.as_deref(), "simulation transport")?;
    }
    debug_assert!(!commands.is_empty());
    debug_assert!(commands.len() <= MAX_DISTRIBUTED_COMMANDS);
    Ok(())
}

pub(crate) fn validate_fault_kind(kind: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        kind,
        &[
            FAULT_DELAY,
            FAULT_DROP,
            FAULT_DUPLICATE,
            FAULT_REORDER,
            FAULT_PARTITION,
            FAULT_REJOIN,
            FAULT_CRASH,
            FAULT_RESTART,
            FAULT_RESOURCE_PRESSURE,
            FAULT_STALE_EVIDENCE,
            FAULT_AMBIENT_STATE_DRIFT,
            FAULT_CORRUPTED_RECEIPT,
            FAULT_UNAUTHORIZED_TRANSPORT,
        ],
        molten_preserves_shell::FieldLabel("distributed fault kind"),
    )
}

pub(crate) fn validate_decision(decision: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        decision,
        &[PASS_DECISION, DENY_DECISION],
        molten_preserves_shell::FieldLabel("distributed decision"),
    )
}

pub(crate) fn validate_event_decision(decision: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        decision,
        &[PASS_DECISION, DENY_DECISION],
        molten_preserves_shell::FieldLabel("simulation event decision"),
    )
}

pub(crate) fn command_tick(index: usize) -> Result<u64> {
    u64::try_from(index).map_err(|_| Failure::invalid_harness("simulation command index exceeds u64"))
}

pub(crate) fn peer_values(peers: &[Peer]) -> Result<Vec<IoValue>> {
    peers
        .iter()
        .map(|peer| {
            Ok(record("peer", vec![
                record("id", vec![string(&peer.id)]),
                record("roles", vec![sequence(peer.roles.iter().map(string).collect())]),
            ]))
        })
        .collect()
}

pub(crate) fn channel_values(channels: &[Channel]) -> Result<Vec<IoValue>> {
    channels
        .iter()
        .map(|channel| {
            Ok(record("channel", vec![
                record("id", vec![string(&channel.id)]),
                record("from", vec![string(&channel.from_peer)]),
                record("to", vec![string(&channel.to_peer)]),
                record("topic", vec![string(&channel.topic)]),
            ]))
        })
        .collect()
}

pub(crate) fn fault_event_values(events: &[FaultEvent]) -> Result<Vec<IoValue>> {
    events
        .iter()
        .map(|event| {
            Ok(record("fault-event", vec![
                record("kind", vec![string(&event.kind)]),
                record("target-kind", vec![string(&event.target_kind)]),
                record("target", vec![string(&event.target)]),
                record("operation", vec![optional_string_value(event.operation_id.as_deref())]),
                record("start-tick", vec![u64_value(event.start_tick)]),
                record("duration-ticks", vec![u64_value(event.span_ticks)]),
                record("diagnostic", vec![string(&event.diagnostic)]),
            ]))
        })
        .collect()
}

pub(crate) fn field(label: &str) -> molten_preserves_shell::FieldLabel<'_> {
    molten_preserves_shell::FieldLabel(label)
}

pub(crate) fn validate_ref(reference: &str, label: molten_preserves_shell::FieldLabel<'_>) -> Result<()> {
    molten_preserves_shell::validate_content_ref_styled(
        reference,
        label,
        molten_preserves_shell::ContentRefErrorStyle::InvalidNamedRef,
    )
}

pub(crate) fn validate_optional_ref(reference: Option<&str>, label: &str) -> Result<()> {
    if let Some(reference) = reference {
        validate_ref(reference, field(label))?;
    }
    Ok(())
}

pub(crate) fn validate_ref_slice(label: &str, refs: &[String]) -> Result<()> {
    crate::ensure_count_at_most(refs.len(), crate::MaxCount(MAX_DISTRIBUTED_REFS), label)?;
    for reference in refs {
        validate_ref(reference, field(label))?;
    }
    Ok(())
}

pub(crate) fn validate_text(label: molten_preserves_shell::FieldLabel<'_>, value: &str) -> Result<()> {
    molten_preserves_shell::validate_non_blank(value, label)
}

pub(crate) fn validate_strings(label: &str, values: &[String], maximum: usize) -> Result<()> {
    crate::ensure_count_at_most(values.len(), crate::MaxCount(maximum), label)?;
    for value in values {
        validate_text(field(label), value)?;
    }
    Ok(())
}

pub(crate) trait DiagnosticSink {
    fn push_bounded(&mut self, diagnostic: String) -> Result<()>;
}

impl DiagnosticSink for Vec<String> {
    fn push_bounded(&mut self, diagnostic: String) -> Result<()> {
        let next = self.len().checked_add(1).ok_or_else(|| Failure::invalid_harness("diagnostic count overflow"))?;
        crate::ensure_count_at_most(next, crate::MaxCount(MAX_DISTRIBUTED_COMMANDS), "diagnostics")?;
        self.push(diagnostic);
        Ok(())
    }
}

pub(crate) fn string_values(label: &str, values: &[String], maximum: usize) -> Result<Vec<IoValue>> {
    validate_strings(label, values, maximum)?;
    Ok(values.iter().map(string).collect())
}

pub(crate) fn record_string(
    value: &preserves::Value<IoValue>,
    record_name: molten_preserves_shell::FieldLabel<'_>,
    context: &str,
) -> Result<String> {
    let field = value_to_iovalue(value);
    let record = field
        .collect_simple_record(record_name.0, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected {} for {context}", record_name.0)))?;
    record[0]
        .as_string()
        .map(|value| value.to_string())
        .ok_or_else(|| Failure::invalid_harness(format!("expected string for {context}")))
}

pub(crate) fn record_ref(
    value: &preserves::Value<IoValue>,
    record_name: molten_preserves_shell::FieldLabel<'_>,
    context: &str,
) -> Result<String> {
    let reference = record_string(value, record_name, context)?;
    validate_ref(&reference, field(context))?;
    Ok(reference)
}

pub(crate) fn record_string_sequence(
    value: &preserves::Value<IoValue>,
    record_name: molten_preserves_shell::FieldLabel<'_>,
    context: &str,
) -> Result<Vec<String>> {
    let field = value_to_iovalue(value);
    let record = field
        .collect_simple_record(record_name.0, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected {} for {context}", record_name.0)))?;
    let sequence = record[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness(format!("expected sequence for {context}")))?;
    sequence
        .iter()
        .map(|item| {
            item.as_string()
                .map(|value| value.to_string())
                .ok_or_else(|| Failure::invalid_harness(format!("expected string sequence item for {context}")))
        })
        .collect()
}

pub(crate) fn record_ref_sequence(
    value: &preserves::Value<IoValue>,
    record_name: molten_preserves_shell::FieldLabel<'_>,
    context: &str,
) -> Result<Vec<String>> {
    let refs = record_string_sequence(value, record_name, context)?;
    validate_ref_slice(context, &refs)?;
    Ok(refs)
}

pub(crate) fn require_schema(
    value: &preserves::Value<IoValue>,
    expected: &str,
    context: molten_preserves_shell::FieldLabel<'_>,
) -> Result<()> {
    let actual = value
        .as_string()
        .ok_or_else(|| Failure::invalid_harness(format!("expected schema string for {}", context.0)))?;
    if actual == expected {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "{} schema mismatch: expected {expected}, got {actual}",
            context.0
        )))
    }
}

pub(crate) fn optional_string_value(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_string_value(value)
}

pub(crate) fn value_to_iovalue(value: &preserves::Value<IoValue>) -> IoValue {
    molten_preserves_shell::value_to_iovalue(value)
}

pub(crate) fn canonical_ref(value: &IoValue) -> Result<String> {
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

pub(crate) fn u64_value(value: u64) -> IoValue {
    molten_preserves_shell::u64_value(value)
}
