#[path = "worker/introduction.rs"]
mod introduction;

type RequestCommand = super::command::worker::Request;
type RunLocalCommand = super::command::worker::RunLocal;
type ScheduleLocalCommand = super::command::worker::ScheduleLocal;
type Failure = molten::failures::Failure;
type FsPath = std::path::Path;
type IoValue = preserves::IOValue;
type JobWorkerExecution = molten::workload::JobWorkerExecution;

struct RequestInput<'a> {
    admission_value: &'a IoValue,
    execution_request_value: &'a IoValue,
    sync_ref: Option<&'a str>,
    target_peer: &'a str,
    stages: &'a [String],
    authority_refs: Vec<String>,
    resource_refs: Vec<String>,
    peer_bootstrap_refs: Vec<String>,
    node_identity_refs: Vec<String>,
    evidence_refs: Vec<String>,
}

pub(super) struct RunInput<'a> {
    pub(super) request_value: &'a IoValue,
    pub(super) target_registry: &'a FsPath,
    pub(super) storage_root: &'a FsPath,
    pub(super) cache_root: &'a FsPath,
    pub(super) chunk_root: &'a FsPath,
    pub(super) admission_value: &'a IoValue,
    pub(super) execution_request_value: &'a IoValue,
    pub(super) transport_root: &'a FsPath,
    pub(super) from_peer: &'a str,
    pub(super) from_actor: &'a str,
    pub(super) topic: &'a str,
    pub(super) source: &'a crate::cli_remote::session::SourceArgs,
    pub(super) ledger_root: Option<&'a FsPath>,
    pub(super) out: &'a FsPath,
}

pub(crate) fn request(args: RequestCommand) -> Result<(), Failure> {
    let admission_value = crate::app::shared::io::read_preserves_file(&args.admission_receipt)?;
    let execution_request_value = crate::app::shared::io::read_preserves_file(&args.execution_request)?;
    let request_value = request_value(RequestInput {
        admission_value: &admission_value,
        execution_request_value: &execution_request_value,
        sync_ref: args.sync_ref.as_deref(),
        target_peer: &args.target_peer,
        stages: &args.stages,
        authority_refs: args.authority_refs,
        resource_refs: args.resource_refs,
        peer_bootstrap_refs: args.peer_bootstrap_refs,
        node_identity_refs: args.node_identity_refs,
        evidence_refs: args.evidence_refs,
    })?;
    let parsed = molten::workload::parse_job_worker_request_value(&request_value)?;
    debug_assert!(!parsed.job_ref.is_empty(), "worker request job_ref must be non-empty");
    debug_assert!(!parsed.request_ref.is_empty(), "worker request_ref must be non-empty");
    super::fmt::emit_job_analysis(&request_value, args.out.as_ref())?;
    eprintln!(
        "job worker-request ok job={} request={} target={} stages={}",
        parsed.job_ref,
        parsed.request_ref,
        parsed.target_peer,
        parsed.stage_ids.len()
    );
    Ok(())
}

pub(crate) fn run_local(args: RunLocalCommand) -> Result<(), Failure> {
    let request_value = crate::app::shared::io::read_preserves_file(&args.request)?;
    let admission_value = crate::app::shared::io::read_preserves_file(&args.admission_receipt)?;
    let execution_request_value = crate::app::shared::io::read_preserves_file(&args.execution_request)?;
    let chunk_root = args.chunks.unwrap_or_else(|| args.target_registry.join("job-chunks"));
    let executed = run_local_execution(RunInput {
        request_value: &request_value,
        target_registry: &args.target_registry,
        storage_root: &args.storage,
        cache_root: &args.cache,
        chunk_root: &chunk_root,
        admission_value: &admission_value,
        execution_request_value: &execution_request_value,
        transport_root: &args.transport_root,
        from_peer: &args.from_peer,
        from_actor: &args.from_actor,
        topic: &args.topic,
        source: &args.source,
        ledger_root: args.ledger.as_deref(),
        out: &args.out,
    })?;
    debug_assert!(!executed.receipt_ref.is_empty(), "worker execution receipt_ref must be non-empty");
    debug_assert!(!executed.result.result_ref.is_empty(), "worker result_ref must be non-empty");
    eprintln!(
        "job worker-run-local {} job={} receipt={} result={} out={}",
        executed.result.decision,
        executed.result.job_ref,
        executed.receipt_ref,
        executed.result.result_ref,
        args.out.display()
    );
    if executed.result.decision == "pass" {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "job worker-run-local denied: {}",
            executed.result.diagnostics.join("; ")
        )))
    }
}

pub(crate) fn schedule_local(args: ScheduleLocalCommand) -> Result<(), Failure> {
    super::plan::local(args)
}

fn request_value(input: RequestInput<'_>) -> Result<IoValue, Failure> {
    let admission = molten::workload::parse_job_admission_receipt_value(input.admission_value)?;
    let execution_request = molten::workload::parse_job_execution_request_value(input.execution_request_value)?;
    let admission_ref = molten::codec::canonical_hash(input.admission_value)?;
    let execution_request_ref = molten::codec::canonical_hash(input.execution_request_value)?;
    if execution_request.admission_ref != admission_ref {
        return Err(Failure::invalid_harness("job worker execution request does not bind admission receipt"));
    }
    if execution_request.job_ref != admission.job_ref {
        return Err(Failure::invalid_harness("job worker execution request job ref mismatches admission"));
    }
    let sync_ref = input.sync_ref.map(str::to_string).unwrap_or_else(|| admission.sync_ref.clone());
    let stage_ids = if input.stages.is_empty() {
        execution_request.stage_ids.clone()
    } else {
        input.stages.to_vec()
    };
    let authority_refs = select_refs(input.authority_refs.clone(), admission.authority_receipt_refs.clone());
    let resource_refs = select_refs(input.resource_refs.clone(), execution_request.resource_refs.clone());
    let stage_refs = StageRefs {
        sync: &sync_ref,
        admission: &admission_ref,
        execution_request: &execution_request_ref,
    };
    let evidence_refs = evidence_refs(&input, stage_refs)?;
    debug_assert_eq!(execution_request.admission_ref, admission_ref, "execution request must bind admission");
    debug_assert_eq!(execution_request.job_ref, admission.job_ref, "execution request job_ref must match admission");
    molten::workload::job_worker_request_value(molten::workload::WorkerRequestValueInput {
        job_ref: &admission.job_ref,
        target_peer: input.target_peer,
        stage_ids: &stage_ids,
        sync_ref: &sync_ref,
        admission_ref: &admission_ref,
        execution_request_ref: &execution_request_ref,
        authority_refs: &authority_refs,
        resource_refs: &resource_refs,
        peer_bootstrap_refs: &input.peer_bootstrap_refs,
        node_identity_refs: &input.node_identity_refs,
        evidence_refs: &evidence_refs,
    })
}

fn select_refs(input: Vec<String>, fallback: Vec<String>) -> Vec<String> {
    if input.is_empty() { fallback } else { input }
}

struct StageRefs<'a> {
    sync: &'a str,
    admission: &'a str,
    execution_request: &'a str,
}

fn evidence_refs(input: &RequestInput<'_>, stage_refs: StageRefs<'_>) -> Result<Vec<String>, Failure> {
    let mut refs = super::core::Items::new(super::JOB_WORKER_CLI_REF_LIMIT, "job worker evidence refs");
    for reference in &input.evidence_refs {
        refs.push_unique(reference.clone())?;
    }
    refs.push_unique(stage_refs.sync.to_string())?;
    refs.push_unique(stage_refs.admission.to_string())?;
    refs.push_unique(stage_refs.execution_request.to_string())?;
    for reference in &input.peer_bootstrap_refs {
        refs.push_unique(reference.clone())?;
    }
    for reference in &input.node_identity_refs {
        refs.push_unique(reference.clone())?;
    }
    Ok(refs.into_vec())
}

pub(super) fn run_local_execution(input: RunInput<'_>) -> Result<JobWorkerExecution, Failure> {
    let request = molten::workload::parse_job_worker_request_value(input.request_value)?;
    let source = crate::cli_remote::session::source(input.source)?;
    let view = source.as_ref().map(|source| source.view(input.topic)).transpose()?;
    let built = molten::workload::job_worker_envelope_with_evidence(
        molten::workload::JobWorkerEnvelopeInput {
            from_peer: input.from_peer,
            from_actor: input.from_actor,
            to_peer: &request.target_peer,
            topic: input.topic,
            request_value: input.request_value,
        },
        view.as_ref(),
    )?;
    let envelope = match built {
        molten::meshspace::EnvelopeBuild::Built(envelope) => *envelope,
        molten::meshspace::EnvelopeBuild::Denied { receipt_value, .. } => {
            return introduction::refuse_sender(input.out, &receipt_value);
        }
    };
    let published = match molten::meshspace::publish_local_gossip_with_evidence(
        input.transport_root,
        &envelope,
        input.from_peer,
        view.as_ref(),
    )? {
        molten::meshspace::EnvelopePublication::Published(published) => published,
        molten::meshspace::EnvelopePublication::Denied { receipt_value } => {
            return introduction::refuse_sender(input.out, &receipt_value);
        }
    };
    let delivery =
        molten::meshspace::deliver_local_gossip(input.transport_root, molten::meshspace::LocalGossipDelivery {
            topic: input.topic,
            envelope_ref: &envelope.envelope_ref,
            receiver_peer: &request.target_peer,
        })?;
    if let Some(source) = source.as_ref() {
        introduction::receive(input.out, source, &delivery.envelope)?;
    }
    let delivery_log =
        molten::meshspace::delivery_log(std::slice::from_ref(&delivery), molten::meshspace::Replayability::Replayable)?;
    let executed = molten::workload::execute_worker_delivery(molten::workload::JobWorkerExecuteInput {
        target_registry: input.target_registry,
        storage_root: input.storage_root,
        cache_root: input.cache_root,
        chunk_root: input.chunk_root,
        delivery: &delivery,
        delivery_log: Some(&delivery_log),
        admission_receipt_value: input.admission_value,
        execution_request_value: input.execution_request_value,
        ledger_root: input.ledger_root,
    })?;
    debug_assert!(!envelope.envelope_ref.is_empty(), "worker envelope_ref must be non-empty");
    debug_assert!(!executed.receipt_ref.is_empty(), "worker execution receipt_ref must be non-empty");
    write_execution(WriteInput {
        run: input,
        envelope: &envelope,
        published: &published,
        delivery: &delivery,
        delivery_log: &delivery_log,
        executed: &executed,
    })?;
    Ok(executed)
}

struct WriteInput<'a> {
    run: RunInput<'a>,
    envelope: &'a molten::meshspace::Envelope,
    published: &'a molten::meshspace::Exchange,
    delivery: &'a molten::meshspace::Delivery,
    delivery_log: &'a molten::meshspace::DeliveryLog,
    executed: &'a molten::workload::JobWorkerExecution,
}

fn write_execution(input: WriteInput<'_>) -> Result<(), Failure> {
    std::fs::create_dir_all(input.run.out).map_err(Failure::from)?;
    for (filename, value) in [
        ("request.preserves", input.run.request_value),
        ("envelope.preserves", &input.envelope.value),
        ("publish-receipt.preserves", &input.published.receipt_value),
        ("delivery-receipt.preserves", &input.delivery.receipt_value),
        ("delivery-log.preserves", &input.delivery_log.value),
        ("assignment.preserves", &input.executed.assignment_value),
        ("result.preserves", &input.executed.result.value),
        ("worker-receipt.preserves", &input.executed.receipt_value),
    ] {
        crate::app::shared::io::write_file(&input.run.out.join(filename), &molten::codec::to_text(value)?)?;
    }
    super::fmt::write_indexed_values(input.run.out, "status", &input.executed.status_values)?;
    if let Some(execution) = input.executed.execution.as_ref() {
        crate::app::shared::io::write_file(
            &input.run.out.join("execution-receipt.preserves"),
            &molten::codec::to_text(&execution.receipt_value)?,
        )?;
        if let Some(run) = execution.run.as_ref() {
            crate::app::shared::io::write_file(
                &input.run.out.join("output.preserves"),
                &molten::codec::to_text(&run.output_value)?,
            )?;
        }
    }
    debug_assert!(input.run.out.join("request.preserves").exists(), "request.preserves must exist");
    debug_assert!(input.run.out.join("worker-receipt.preserves").exists(), "worker-receipt.preserves must exist");
    Ok(())
}
