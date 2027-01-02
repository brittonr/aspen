//! `IOValue` faces of the kernel's worker requests, results, receipts, schedule receipts, and
//! schedule replay, and the remote-dataspace envelope that carries a worker request.

#[derive(Debug, Clone, Copy)]
pub struct JobWorkerEnvelopeInput<'a> {
    pub from_peer: &'a str,
    pub from_actor: &'a str,
    pub to_peer: &'a str,
    pub topic: &'a str,
    pub request_value: &'a super::super::IoValue,
}

fn denied(error: molten_job_dag_core::denial::WorkflowError) -> super::super::Failure {
    super::super::bridge::convert::denied(error)
}

pub fn job_worker_request_value(
    input: super::super::WorkerRequestValueInput<'_>,
) -> super::super::Result<super::super::IoValue> {
    super::super::bridge::convert::shell(molten_job_dag_core::delegation::worker_request_value(input).map_err(denied)?)
}

pub fn parse_job_worker_request_value(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::JobWorkerRequest> {
    let packed = super::super::bridge::convert::packed(value)?;
    let request =
        molten_job_dag_core::delegation::parse_worker_request_value(&packed, &super::super::bridge::ports::ValueOrder)
            .map_err(denied)?;
    request.map_values(&mut super::super::bridge::convert::shell)
}

pub fn parse_job_worker_result_value(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::JobWorkerResult> {
    let packed = super::super::bridge::convert::packed(value)?;
    let result = molten_job_dag_core::delegation::parse_worker_result_value(&packed).map_err(denied)?;
    result.map_values(&mut super::super::bridge::convert::shell)
}

pub fn parse_job_worker_receipt_value(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::JobWorkerReceipt> {
    let packed = super::super::bridge::convert::packed(value)?;
    let receipt = molten_job_dag_core::delegation::parse_worker_receipt_value(&packed).map_err(denied)?;
    receipt.map_values(&mut super::super::bridge::convert::shell)
}

pub fn parse_job_worker_schedule_receipt_value(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::JobWorkerScheduleReceipt> {
    let packed = super::super::bridge::convert::packed(value)?;
    let receipt = molten_job_dag_core::delegation::parse_worker_schedule_receipt_value(&packed).map_err(denied)?;
    receipt.map_values(&mut super::super::bridge::convert::shell)
}

pub fn job_worker_schedule_receipt_value(
    input: super::super::WorkerScheduleReceiptValueInput<'_>,
) -> super::super::Result<super::super::IoValue> {
    super::super::bridge::convert::shell(
        molten_job_dag_core::delegation::worker_schedule_receipt_value(input).map_err(denied)?,
    )
}

pub fn validate_worker_schedule_replay(
    input: super::super::JobWorkerScheduleReplayInput<'_>,
) -> super::super::Result<super::super::JobWorkerScheduleReplayReport> {
    let report = molten_job_dag_core::delegation::validate_worker_schedule_replay(input).map_err(denied)?;
    report.map_values(&mut super::super::bridge::convert::shell)
}

/// A remote-dataspace message envelope carrying a worker request to its target peer.
pub fn job_worker_envelope_with_evidence(
    input: JobWorkerEnvelopeInput<'_>,
    session: Option<&crate::meshspace::SenderSessionView<'_>>,
) -> super::super::Result<crate::meshspace::EnvelopeBuild> {
    let request = parse_job_worker_request_value(input.request_value)?;
    if input.to_peer != request.target_peer {
        return Err(super::super::Failure::invalid_harness(format!(
            "job worker envelope target {} does not match request target {}",
            input.to_peer, request.target_peer
        )));
    }
    debug_assert_eq!(input.to_peer, request.target_peer);
    debug_assert!(!input.topic.is_empty());
    let envelope = crate::meshspace::EnvelopeInput {
        from_peer: input.from_peer.to_string(),
        from_actor: input.from_actor.to_string(),
        to_peer: input.to_peer.to_string(),
        topic: input.topic.to_string(),
        operation: crate::meshspace::Operation::Message,
        payload: input.request_value.clone(),
        content_refs: Vec::new(),
        capability_refs: request.authority_refs.clone(),
        evidence_refs: super::super::bridge::fields::sorted_unique(&request.evidence_refs),
    };
    crate::meshspace::build_envelope_with_evidence(envelope, session)
}
