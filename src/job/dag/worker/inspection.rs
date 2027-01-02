//! The checks a target peer runs over a delivered job worker request before it executes anything
//! (the remote-dataspace delivery and its replayable log, the hash bindings of the execution
//! request and admission receipt, the job, sync, stage and evidence bindings across the three
//! records, the admitted authority and resource refs, and that execution reads target state only),
//! and what the loopback execution it then ran produced.

/// The outcome of the delivery checks: the diagnostics and checks in order, the delivery log bound
/// to the request envelope, and whether every check other than the delivery log passed.
pub(in super::super) struct DeliveryChecks {
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) checks: Vec<(&'static str, &'static str)>,
    pub(in super::super) delivery_log_ref: Option<String>,
    pub(in super::super) has_recorded_delivery: bool,
    pub(in super::super) is_preliminary_pass: bool,
}

impl DeliveryChecks {
    /// `pass` for a passing execution of a recorded delivery, `non-replayable` for a passing
    /// execution of a live unrecorded one, otherwise `deny`.
    pub(in super::super) fn final_decision(&self, is_execution_pass: bool) -> &'static str {
        if !is_execution_pass {
            return "deny";
        }
        if self.has_recorded_delivery {
            "pass"
        } else {
            "non-replayable"
        }
    }
}

/// What a worker's loopback execution produced, with the resource accounting ref it adds.
pub(in super::super) struct WorkerOutputs {
    pub(in super::super) execution_receipt_ref: Option<String>,
    pub(in super::super) output_refs: Vec<String>,
    pub(in super::super) stage_receipt_refs: Vec<(String, String)>,
    pub(in super::super) resource_receipt_refs: Vec<String>,
    pub(in super::super) is_execution_pass: bool,
}

/// The outputs of `execution`; its diagnostics are appended to `diagnostics`.
pub(in super::super) fn worker_outputs(
    request: &super::super::JobWorkerRequest,
    execution: Option<&super::super::JobExecutionLoopback>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<WorkerOutputs> {
    let execution_receipt_ref = execution.map(|execution| execution.receipt_ref.clone());
    let mut output_refs = Vec::new();
    let mut stage_receipt_refs = Vec::new();
    let mut resource_receipt_refs = request.resource_refs.clone();
    super::super::bridge::fields::push_bounded(
        &mut resource_receipt_refs,
        super::super::bridge::fields::local_ref(
            "job-worker-resource-accounting",
            crate::codec::FieldLabel(&request.request_ref),
        ),
        super::super::bridge::fields::MAX_JOB_REFS,
        "job worker resource receipt refs",
    )?;
    if let Some(execution) = execution {
        if let Some(run) = execution.run.as_ref() {
            output_refs = run.output_refs.clone();
            stage_receipt_refs = molten_job_dag_core::delegation::worker_stage_receipts(
                &execution.admission.stage_order,
                &run.stage_receipt_refs,
            )
            .map_err(super::super::bridge::convert::denied)?;
        }
        diagnostics.extend_cloned_items(&execution.diagnostics);
    }
    debug_assert!(!resource_receipt_refs.is_empty());
    debug_assert_eq!(execution_receipt_ref.is_some(), execution.is_some());
    Ok(WorkerOutputs {
        execution_receipt_ref,
        output_refs,
        stage_receipt_refs,
        resource_receipt_refs,
        is_execution_pass: execution.is_some_and(|execution| execution.decision == "pass"),
    })
}

#[derive(Default)]
struct DeliveryCheckBuffers {
    diagnostics: Vec<String>,
    checks: Vec<(&'static str, &'static str)>,
}

impl DeliveryCheckBuffers {
    fn push(&mut self, name: &'static str, is_pass: bool) {
        super::super::bridge::fields::push_check(&mut self.checks, name, is_pass);
    }

    fn note(&mut self, value: impl Into<String>) {
        self.diagnostics.push(value.into());
    }

    fn finish(self, delivery_log_ref: Option<String>, has_recorded_delivery: bool) -> DeliveryChecks {
        let is_preliminary_pass = self
            .checks
            .iter()
            .filter(|(name, _)| *name != "recorded-delivery-log")
            .all(|(_, value)| *value == "pass");
        DeliveryChecks {
            diagnostics: self.diagnostics,
            checks: self.checks,
            delivery_log_ref,
            has_recorded_delivery,
            is_preliminary_pass,
        }
    }
}

/// Every delivery check over `request` as `input` delivered it, in check order.
pub(in super::super) fn collect_delivery_checks(
    input: &super::super::JobWorkerExecuteInput<'_>,
    request: &super::super::JobWorkerRequest,
) -> super::super::Result<DeliveryChecks> {
    let mut buffers = DeliveryCheckBuffers::default();
    let (delivery_log_ref, has_recorded_delivery) = push_delivery_checks(input, request, &mut buffers);
    let (execution_request, admission) = push_input_checks(input, request, &mut buffers)?;
    push_reference_checks(request, &execution_request, &admission, &mut buffers);
    push_evidence_checks(request, &execution_request, &admission, &mut buffers);
    push_authority_checks(request, &admission, &mut buffers);
    push_target_state_check(request, &execution_request, &mut buffers)?;
    Ok(buffers.finish(delivery_log_ref, has_recorded_delivery))
}

fn push_delivery_checks(
    input: &super::super::JobWorkerExecuteInput<'_>,
    request: &super::super::JobWorkerRequest,
    buffers: &mut DeliveryCheckBuffers,
) -> (Option<String>, bool) {
    let has_message_operation = input.delivery.envelope.operation == crate::meshspace::Operation::Message;
    buffers.push("remote-dataspace-message", has_message_operation);
    if !has_message_operation {
        buffers.note("job worker request was not delivered as a remote dataspace message");
    }

    let has_target_binding = input.delivery.envelope.to_peer == request.target_peer;
    buffers.push("target-peer-binding", has_target_binding);
    if !has_target_binding {
        buffers.note(format!(
            "job worker envelope target {} does not match request target {}",
            input.delivery.envelope.to_peer, request.target_peer
        ));
    }

    let delivery_log_ref = input.delivery_log.map(|log| log.log_ref.clone());
    let has_recorded_delivery = input.delivery_log.is_some_and(|log| {
        log.replayable
            && log.entries.iter().any(|entry| entry.envelope.envelope_ref == input.delivery.envelope.envelope_ref)
    });
    buffers.push("recorded-delivery-log", has_recorded_delivery);
    if !has_recorded_delivery {
        buffers.note("job worker delivery log is missing, non-replayable, or does not bind request envelope");
    }
    debug_assert!(buffers.checks.len() >= 3);
    debug_assert!(!has_recorded_delivery || delivery_log_ref.is_some());
    (delivery_log_ref, has_recorded_delivery)
}

fn push_input_checks(
    input: &super::super::JobWorkerExecuteInput<'_>,
    request: &super::super::JobWorkerRequest,
    buffers: &mut DeliveryCheckBuffers,
) -> super::super::Result<(super::super::JobExecutionRequest, super::super::JobAdmissionReceipt)> {
    let execution_request_ref = crate::codec::canonical_hash(input.execution_request_value)?;
    let has_execution_request_ref = execution_request_ref == request.execution_request_ref;
    buffers.push("execution-request-ref-binding", has_execution_request_ref);
    if !has_execution_request_ref {
        buffers.note(format!(
            "job worker execution request hashes to {execution_request_ref}, expected {}",
            request.execution_request_ref
        ));
    }
    let execution_request = super::super::parse_job_execution_request_value(input.execution_request_value)?;

    let admission_ref = crate::codec::canonical_hash(input.admission_receipt_value)?;
    let has_admission_ref = admission_ref == request.admission_ref;
    buffers.push("admission-ref-binding", has_admission_ref);
    if !has_admission_ref {
        buffers.note(format!(
            "job worker admission receipt hashes to {admission_ref}, expected {}",
            request.admission_ref
        ));
    }
    let admission = super::super::parse_job_admission_receipt_value(input.admission_receipt_value)?;
    debug_assert!(!execution_request_ref.is_empty());
    debug_assert!(!admission_ref.is_empty());
    Ok((execution_request, admission))
}

fn push_reference_checks(
    request: &super::super::JobWorkerRequest,
    execution_request: &super::super::JobExecutionRequest,
    admission: &super::super::JobAdmissionReceipt,
    buffers: &mut DeliveryCheckBuffers,
) {
    let has_job_binding = request.job_ref == execution_request.job_ref && request.job_ref == admission.job_ref;
    buffers.push("job-ref-binding", has_job_binding);
    if !has_job_binding {
        buffers.note("job worker request, execution request, and admission job refs diverge");
    }

    let has_sync_binding = request.sync_ref == admission.sync_ref;
    buffers.push("sync-ref-binding", has_sync_binding);
    if !has_sync_binding {
        buffers.note(format!(
            "job worker sync ref {} does not match admission sync {}",
            request.sync_ref, admission.sync_ref
        ));
    }

    let has_execution_admission_binding = execution_request.admission_ref == request.admission_ref;
    buffers.push("execution-admission-ref-binding", has_execution_admission_binding);
    if !has_execution_admission_binding {
        buffers.note("job worker execution request does not bind worker admission ref");
    }
    debug_assert!(buffers.checks.len() >= 3);
    debug_assert!(!request.job_ref.is_empty());
}

fn push_evidence_checks(
    request: &super::super::JobWorkerRequest,
    execution_request: &super::super::JobExecutionRequest,
    admission: &super::super::JobAdmissionReceipt,
    buffers: &mut DeliveryCheckBuffers,
) {
    let is_stage_binding = if request.stage_ids.is_empty() {
        execution_request.stage_ids == admission.stage_order
    } else {
        request.stage_ids == execution_request.stage_ids && request.stage_ids == admission.stage_order
    };
    buffers.push("selected-stage-binding", is_stage_binding);
    if !is_stage_binding {
        buffers.note("job worker selected stages do not match execution/admission stage order");
    }

    let has_evidence_ref = |wanted: &String| request.evidence_refs.iter().any(|reference| reference == wanted);
    let has_evidence_refs = has_evidence_ref(&request.sync_ref)
        && has_evidence_ref(&request.admission_ref)
        && has_evidence_ref(&request.execution_request_ref);
    buffers.push("sync-admission-execution-evidence", has_evidence_refs);
    if !has_evidence_refs {
        buffers.note("job worker evidence refs must bind sync, admission, and execution request refs");
    }

    let has_bootstrap_identity = !request.peer_bootstrap_refs.is_empty() && !request.node_identity_refs.is_empty();
    buffers.push("peer-bootstrap-node-identity-binding", has_bootstrap_identity);
    if !has_bootstrap_identity {
        buffers.note("job worker requires peer bootstrap and node identity evidence separate from transport");
    }
    debug_assert!(buffers.checks.len() >= 3);
    debug_assert!(!request.sync_ref.is_empty());
}

fn push_authority_checks(
    request: &super::super::JobWorkerRequest,
    admission: &super::super::JobAdmissionReceipt,
    buffers: &mut DeliveryCheckBuffers,
) {
    let has_authority = !request.authority_refs.is_empty()
        && !admission.authority_receipt_refs.is_empty()
        && super::super::launch::targeting::refs_are_bound_in_admission(&request.authority_refs, &admission.refs);
    buffers.push("authority-binding", has_authority);
    if !has_authority {
        buffers.note("job worker missing explicit authority refs admitted for job:execute");
    }

    let has_resource = !request.resource_refs.is_empty()
        && admission.resource_verdict == "pass"
        && super::super::launch::targeting::refs_are_bound_in_admission(&request.resource_refs, &admission.refs);
    buffers.push("resource-binding", has_resource);
    if !has_resource {
        buffers.note("job worker missing admitted resource refs");
    }
}

fn push_target_state_check(
    request: &super::super::JobWorkerRequest,
    execution_request: &super::super::JobExecutionRequest,
    buffers: &mut DeliveryCheckBuffers,
) -> super::super::Result<()> {
    let source_registry_marker = ["source-registry"];
    let is_request_has_source_registry =
        crate::codec::find_named_structural_marker(&request.value, &source_registry_marker)?.is_some();
    let is_execution_has_source_registry =
        crate::codec::find_named_structural_marker(&execution_request.value, &source_registry_marker)?.is_some();
    let has_target_state_only = execution_request.target_peer == request.target_peer
        && !is_request_has_source_registry
        && !is_execution_has_source_registry;
    buffers.push("target-state-only", has_target_state_only);
    if !has_target_state_only {
        buffers.note("job worker execution request must run from target roots only");
    }
    Ok(())
}
