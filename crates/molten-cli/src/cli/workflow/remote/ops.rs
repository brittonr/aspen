type Command = super::RemoteCommand;
type EnvelopeCommand = super::RemoteEnvelopeCommand;
type FilePath = std::path::PathBuf;
type FilePathRef = std::path::Path;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::Envelope { command } => run_remote_envelope_command(command),
        Command::Session { command } => super::session::run(command),
        Command::PublishLocal {
            transport_root,
            envelope,
            node,
            receipt_out,
            source,
        } => publish_local(transport_root, envelope, node, receipt_out, source),
        command @ Command::DeliverLocal { .. } => deliver_local(command),
        Command::RunTwoPeer { transport_root, out } => run_two_peer(transport_root, out),
        Command::Gate {
            delivery_log,
            admission_receipts,
            turn_context_refs,
            receipt_out,
        } => gate(delivery_log, admission_receipts, turn_context_refs, receipt_out),
    }
}

fn publish_local(
    transport_root: FilePath,
    envelope: FilePath,
    node: String,
    receipt_out: Option<FilePath>,
    source: super::session::SourceArgs,
) -> Outcome<()> {
    let envelope_value = crate::cli::shared::io::read_preserves_file(&envelope)?;
    let envelope = molten::meshspace::parse_envelope(&envelope_value)?;
    let source = super::session::source(&source)?;
    let view = source.as_ref().map(|source| source.view(&envelope.topic)).transpose()?;
    let published = match molten::meshspace::publish_local_gossip_with_evidence(
        &transport_root,
        &envelope,
        &node,
        view.as_ref(),
    )? {
        molten::meshspace::EnvelopePublication::Published(published) => published,
        molten::meshspace::EnvelopePublication::Denied { receipt_value } => {
            crate::cli::shared::io::emit_named_receipt(receipt_out.as_ref(), "remote sender denial", &receipt_value)?;
            return Err(molten::failures::Failure::invalid_harness("remote sender introduction denied"));
        }
    };
    crate::cli::shared::io::emit_named_receipt(
        receipt_out.as_ref(),
        "remote dataspace publish receipt",
        &published.receipt_value,
    )?;
    println!("remote publish-local ok envelope={} root={}", published.envelope_ref, transport_root.display());
    Ok(())
}

fn deliver_local(command: Command) -> Outcome<()> {
    let Command::DeliverLocal {
        transport_root,
        topic,
        envelope_ref,
        receiver_peer,
        out,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("deliver-local"));
    };
    let delivered = molten::meshspace::deliver_local_gossip(&transport_root, &topic, &envelope_ref, &receiver_peer)?;
    if let Some(out) = out {
        crate::cli::shared::io::write_file(&out, &molten::codec::to_text(&delivered.envelope.value)?)?;
        println!("remote delivered envelope {} written to {}", delivered.envelope.envelope_ref, out.display());
    }
    crate::cli::shared::io::emit_named_receipt(
        receipt_out.as_ref(),
        "remote dataspace deliver receipt",
        &delivered.receipt_value,
    )?;
    println!(
        "remote deliver-local ok envelope={} topic={} receiver={}",
        delivered.envelope.envelope_ref, topic, receiver_peer
    );
    Ok(())
}

fn run_two_peer(transport_root: FilePath, out: FilePath) -> Outcome<()> {
    let harness = molten::meshspace::two_peer_service_ready_harness(&transport_root, remote_evidence_fixture()?)?;
    std::fs::create_dir_all(&out).map_err(molten::failures::Failure::from)?;
    write_two_peer_outputs(&out, &harness)?;
    println!(
        "remote run-two-peer ok delivery_log={} gate_receipt={} out={}",
        harness.delivery_log.log_ref,
        molten::codec::canonical_hash(&harness.receipt_value)?,
        out.display()
    );
    Ok(())
}

fn write_two_peer_outputs(out: &FilePathRef, harness: &molten::meshspace::TwoPeerHarness) -> Outcome<()> {
    crate::cli::shared::io::write_file(
        &out.join("delivery-log.preserves"),
        &molten::codec::to_text(&harness.delivery_log.value)?,
    )?;
    crate::cli::shared::io::write_file(
        &out.join("admission-receipt.preserves"),
        &molten::codec::to_text(&harness.admission_receipt_value)?,
    )?;
    crate::cli::shared::io::write_file(
        &out.join("gate-receipt.preserves"),
        &molten::codec::to_text(&harness.receipt_value)?,
    )?;
    let turn_context_ref = remote_gate_turn_context_ref(&harness.receipt_value)?;
    let summary = two_peer_summary(harness, &turn_context_ref)?;
    crate::cli::shared::io::write_file(
        &out.join("turn-context-ref.preserves"),
        &molten::codec::to_text(&molten::codec::string(&turn_context_ref))?,
    )?;
    crate::cli::shared::io::write_file(&out.join("summary.preserves"), &molten::codec::to_text(&summary)?)
}

fn two_peer_summary(
    harness: &molten::meshspace::TwoPeerHarness,
    turn_context_ref: &str,
) -> Outcome<preserves::IOValue> {
    Ok(molten::codec::record("remote-dataspace-summary-v1", vec![
        molten::codec::record("delivery-log", vec![molten::codec::string(&harness.delivery_log.log_ref)]),
        molten::codec::record("admission-receipt", vec![molten::codec::string(&molten::codec::canonical_hash(
            &harness.admission_receipt_value,
        )?)]),
        molten::codec::record("gate-receipt", vec![molten::codec::string(&molten::codec::canonical_hash(
            &harness.receipt_value,
        )?)]),
        molten::codec::record("turn-context-ref", vec![molten::codec::string(turn_context_ref)]),
    ]))
}

fn gate(
    delivery_log: FilePath,
    admission_receipts: Vec<FilePath>,
    turn_context_refs: Vec<String>,
    receipt_out: Option<FilePath>,
) -> Outcome<()> {
    let log_value = crate::cli::shared::io::read_preserves_file(&delivery_log)?;
    let log = molten::meshspace::parse_delivery_log(&log_value)?;
    let receipts = admission_receipts
        .iter()
        .map(|path| crate::cli::shared::io::read_preserves_file(path))
        .collect::<Outcome<Vec<_>>>()?;
    let receipt = molten::meshspace::gate_receipt_value(&log, &receipts, &turn_context_refs)?;
    crate::cli::shared::io::emit_named_receipt(receipt_out.as_ref(), "remote dataspace gate receipt", &receipt)
}

fn run_remote_envelope_command(command: EnvelopeCommand) -> Outcome<()> {
    match command {
        EnvelopeCommand::Build {
            from_peer,
            from_actor,
            to_peer,
            topic,
            operation,
            payload,
            content_refs,
            capability_refs,
            evidence_refs,
            out,
            source,
            receipt_out,
        } => {
            let payload = crate::cli::shared::io::read_preserves_file(&payload)?;
            let operation = parse_remote_operation(&operation)?;
            let source = super::session::source(&source)?;
            let view = source.as_ref().map(|source| source.view(&topic)).transpose()?;
            let built = molten::meshspace::build_envelope_with_evidence(
                molten::meshspace::EnvelopeInput {
                    from_peer,
                    from_actor,
                    to_peer,
                    topic,
                    operation,
                    payload,
                    content_refs,
                    capability_refs,
                    evidence_refs,
                },
                view.as_ref(),
            )?;
            let envelope = match built {
                molten::meshspace::EnvelopeBuild::Built(envelope) => *envelope,
                molten::meshspace::EnvelopeBuild::Denied {
                    receipt_value,
                    diagnostics,
                } => {
                    crate::cli::shared::io::emit_named_receipt(
                        receipt_out.as_ref(),
                        "remote sender denial",
                        &receipt_value,
                    )?;
                    return Err(molten::failures::Failure::invalid_harness(diagnostics.join("; ")));
                }
            };
            crate::cli::shared::io::write_file(&out, &molten::codec::to_text(&envelope.value)?)?;
            println!("remote envelope {} written to {}", envelope.envelope_ref, out.display());
            Ok(())
        }
    }
}

pub(super) fn parse_remote_operation(operation: &str) -> Outcome<molten::meshspace::Operation> {
    match operation {
        "message" => Ok(molten::meshspace::Operation::Message),
        "assert" => Ok(molten::meshspace::Operation::Assert),
        "retract" => Ok(molten::meshspace::Operation::Retract),
        "observe" => Ok(molten::meshspace::Operation::Observe),
        _ => Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported remote dataspace operation {operation}; expected message/assert/retract/observe"
        ))),
    }
}

fn remote_evidence_fixture() -> Outcome<molten::meshspace::DeliveryEvidence> {
    Ok(molten::meshspace::DeliveryEvidence {
        peer_bootstrap_refs: vec![remote_cli_synthetic_ref("remote-bootstrap")?],
        capability_refs: vec![remote_cli_synthetic_ref("remote-capability")?],
        policy_refs: vec![remote_cli_synthetic_ref("remote-policy")?],
        resource_refs: vec![remote_cli_synthetic_ref("remote-resource")?],
        authority_refs: vec![remote_cli_synthetic_ref("remote-authority")?],
    })
}

fn remote_cli_synthetic_ref(label: &str) -> Outcome<String> {
    molten::codec::canonical_hash(&molten::codec::record("remote-cli-ref", vec![molten::codec::string(label)]))
}

fn remote_gate_turn_context_ref(gate_receipt: &preserves::IOValue) -> Outcome<String> {
    let fields = gate_receipt
        .collect_simple_record("remote-dataspace-gate-receipt-v1", Some(7))
        .ok_or_else(|| molten::failures::Failure::invalid_harness("expected remote dataspace gate receipt"))?;
    let context = molten::codec::value_to_iovalue(&fields[4]);
    let refs = context
        .collect_simple_record("turn-journal-context-refs", Some(1))
        .ok_or_else(|| molten::failures::Failure::invalid_harness("expected remote turn context refs"))?;
    let sequence = refs[0]
        .collect_sequence()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("expected turn context ref sequence"))?;
    let first = sequence
        .iter()
        .next()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("missing turn context ref"))?;
    first
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| molten::failures::Failure::invalid_harness("expected string turn context ref"))
}

pub(super) fn remote_dataspace_gate_summary(value: &preserves::IOValue) -> Outcome<String> {
    if molten::journal::artifact_kind(value) != "remote-dataspace-gate-receipt" {
        return Err(molten::failures::Failure::invalid_harness("not a remote dataspace gate receipt"));
    }
    Ok(format!("remote dataspace gate receipt ref={}", molten::codec::canonical_hash(value)?))
}

fn wrong_handler(name: &str) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("remote {name} handler called with another command"))
}
