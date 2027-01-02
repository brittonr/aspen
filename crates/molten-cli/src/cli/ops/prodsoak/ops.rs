type Command = super::def::Command;
type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

mod readiness;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::EvidenceExport(args) => evidence_export(*args),
        Command::Durability(args) => durability(*args),
        Command::FaultCase(args) => fault_case(*args),
        Command::ResourceEnvelope(args) => resource_envelope(*args),
        Command::FaultMatrix(args) => fault_matrix(*args),
        Command::RunReceipt(args) => run_receipt(*args),
        Command::Show { artifact } => show(artifact),
        other => readiness::run(other),
    }
}

fn evidence_export(args: super::def::soak::EvidenceExportArgs) -> Outcome<()> {
    let super::def::soak::EvidenceExportArgs {
        node,
        node_evidence,
        artifacts,
        logs,
        out,
    } = args;
    let node_evidence_ref = crate::app::shared::io::preserves_file_ref(&node_evidence)?;
    let artifact_refs = crate::app::shared::io::preserves_file_refs(&artifacts)?;
    let log_refs = crate::app::shared::io::raw_file_refs(&logs)?;
    let value = molten::burnin::evidence_export_value(&molten::burnin::EvidenceExportInput {
        node: &node,
        node_evidence_ref: &node_evidence_ref,
        artifact_refs: &artifact_refs,
        log_refs: &log_refs,
    })?;
    let reference = molten::codec::canonical_hash(&value)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(value.is_record());
    emit_value(out.as_ref(), &value, &format!("prod-soak evidence-export ref={reference} node={node}"))
}

fn durability(args: super::def::soak::DurabilityArgs) -> Outcome<()> {
    let super::def::soak::DurabilityArgs {
        scenario,
        queued_control_refs,
        recovery_refs,
        ledger_refs,
        chunk_refs,
        retention_refs,
        decision,
        diagnostics,
        caveats,
        out,
    } = args;
    let value = molten::burnin::durability_value(&molten::burnin::DurabilityInput {
        decision: &decision,
        scenario: &scenario,
        queued_control_refs: &queued_control_refs,
        recovery_refs: &recovery_refs,
        ledger_refs: &ledger_refs,
        chunk_refs: &chunk_refs,
        retention_refs: &retention_refs,
        diagnostics: &diagnostics,
        caveats: &caveats,
    })?;
    let reference = molten::codec::canonical_hash(&value)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(value.is_record());
    emit_value(
        out.as_ref(),
        &value,
        &format!("prod-soak durability ref={reference} decision={decision} scenario={scenario}"),
    )
}

fn fault_case(args: super::def::soak::FaultCaseArgs) -> Outcome<()> {
    let super::def::soak::FaultCaseArgs {
        scenario,
        fault_kind,
        injection,
        expected_outcome,
        evidence_refs,
        denial_refs,
        decision,
        replay_status,
        diagnostics,
        caveats,
        out,
    } = args;
    let value = molten::burnin::fault_case_value(&molten::burnin::FaultCaseInput {
        decision: &decision,
        scenario: &scenario,
        fault_kind: &fault_kind,
        injection: &injection,
        expected_outcome: &expected_outcome,
        evidence_refs: &evidence_refs,
        denial_refs: &denial_refs,
        replay_status: &replay_status,
        diagnostics: &diagnostics,
        caveats: &caveats,
    })?;
    let reference = molten::codec::canonical_hash(&value)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(value.is_record());
    emit_value(
        out.as_ref(),
        &value,
        &format!("prod-soak fault-case ref={reference} decision={decision} fault={fault_kind}"),
    )
}

fn resource_envelope(args: super::def::soak::ResourceEnvelopeArgs) -> Outcome<()> {
    let super::def::soak::ResourceEnvelopeArgs {
        scenario,
        queue_depth,
        max_queue_depth,
        receipt_bytes,
        max_receipt_bytes,
        store_bytes,
        max_store_bytes,
        delivery_latency_ms,
        max_delivery_latency_ms,
        recovery_time_ms,
        max_recovery_time_ms,
        pressure_refs,
        denial_refs,
        decision,
        diagnostics,
        caveats,
        out,
    } = args;
    let value = molten::burnin::resource_envelope_value(&molten::burnin::ResourceEnvelopeInput {
        decision: &decision,
        scenario: &scenario,
        queue_depth,
        max_queue_depth,
        receipt_bytes,
        max_receipt_bytes,
        store_bytes,
        max_store_bytes,
        delivery_latency_ms,
        max_delivery_latency_ms,
        recovery_time_ms,
        max_recovery_time_ms,
        pressure_refs: &pressure_refs,
        denial_refs: &denial_refs,
        diagnostics: &diagnostics,
        caveats: &caveats,
    })?;
    let reference = molten::codec::canonical_hash(&value)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(value.is_record());
    emit_value(
        out.as_ref(),
        &value,
        &format!(
            "prod-soak resource-envelope ref={reference} decision={decision} queue={queue_depth}/{max_queue_depth}"
        ),
    )
}

fn fault_matrix(args: super::def::soak::FaultMatrixArgs) -> Outcome<()> {
    let super::def::soak::FaultMatrixArgs {
        scenario,
        fault_cases,
        fault_kinds,
        decision,
        diagnostics,
        caveats,
        out,
    } = args;
    let fault_case_refs = crate::app::shared::io::preserves_file_refs(&fault_cases)?;
    let value = molten::burnin::fault_matrix_value(&molten::burnin::FaultMatrixInput {
        decision: &decision,
        scenario: &scenario,
        fault_case_refs: &fault_case_refs,
        fault_kinds: &fault_kinds,
        diagnostics: &diagnostics,
        caveats: &caveats,
    })?;
    let reference = molten::codec::canonical_hash(&value)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(value.is_record());
    emit_value(
        out.as_ref(),
        &value,
        &format!("prod-soak fault-matrix ref={reference} decision={decision} faults={}", fault_kinds.len()),
    )
}

fn run_receipt(args: super::def::soak::RunReceiptArgs) -> Outcome<()> {
    let super::def::soak::RunReceiptArgs {
        topology,
        node_evidence,
        scenario,
        fault_profile,
        peer_ticket_refs,
        control_refs,
        remote_service_refs,
        job_refs,
        coordination_refs,
        evidence_exports,
        fault_refs,
        durability_refs,
        resource_refs,
        decision,
        replay_status,
        diagnostics,
        logs,
        caveats,
        out,
    } = args;
    let topology_ref = crate::app::shared::io::preserves_file_ref(&topology)?;
    let node_evidence_refs = crate::app::shared::io::preserves_file_refs(&node_evidence)?;
    let evidence_export_refs = crate::app::shared::io::preserves_file_refs(&evidence_exports)?;
    let log_refs = crate::app::shared::io::raw_file_refs(&logs)?;
    let value = molten::burnin::run_value(&molten::burnin::RunInput {
        decision: &decision,
        scenario: &scenario,
        topology_ref: &topology_ref,
        fault_profile: &fault_profile,
        node_evidence_refs: &node_evidence_refs,
        peer_ticket_refs: &peer_ticket_refs,
        control_refs: &control_refs,
        remote_service_refs: &remote_service_refs,
        job_refs: &job_refs,
        coordination_refs: &coordination_refs,
        evidence_export_refs: &evidence_export_refs,
        fault_refs: &fault_refs,
        durability_refs: &durability_refs,
        resource_refs: &resource_refs,
        replay_status: &replay_status,
        diagnostics: &diagnostics,
        log_refs: &log_refs,
        caveats: &caveats,
    })?;
    let reference = molten::codec::canonical_hash(&value)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(value.is_record());
    emit_value(
        out.as_ref(),
        &value,
        &format!("prod-soak run ref={reference} decision={decision} scenario={scenario}"),
    )
}

fn emit_value(out: Option<&FilePath>, value: &preserves::IOValue, summary: &str) -> Outcome<()> {
    let is_written_to_file = crate::app::shared::io::write_optional_preserves(out, value)?;
    crate::app::shared::io::print_or_log_summary(is_written_to_file, summary);
    Ok(())
}

fn show(artifact: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    let reference = molten::codec::canonical_hash(&value)?;
    let rendered = molten::codec::to_text(&value)?;
    let kind = super::def::artifact_kind(&rendered);
    println!("prod-soak {kind} ref={reference} path={}", artifact.display());
    Ok(())
}

fn wrong_handler(name: &str) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("prod-soak {name} handler called with another command"))
}
