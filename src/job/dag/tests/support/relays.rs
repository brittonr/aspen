//! The worker fixture: admission and execution request on the target, the worker request, and its
//! recorded local-gossip delivery from `peer:a`.

use super::*;

pub(crate) fn flow_parts(target: &FilePath, installed: &JobInstall, sync_ref: &str) -> FlowParts {
    let context_ref = install_job_execute_authority_context(target, &installed.job_ref);
    let source_gate_ref = install_clean_octet_gate(target);
    let resource_refs = vec![test_ref("worker-resource-a"), test_ref("worker-resource-b")];
    let admission_request = job_admission_request_value(AdmissionRequestValueInput {
        job_ref: &installed.job_ref,
        sync_ref,
        stage_ids: &[],
        target_peer: "peer:b",
        policy_refs: &[test_ref("worker-admission-policy")],
        capability_refs: std::slice::from_ref(&context_ref),
        evidence_refs: &[sync_ref.to_string(), source_gate_ref],
        resource_refs: &resource_refs,
    })
    .expect("worker admission request");
    let admission = admission_loopback(target, &admission_request).expect("worker admission");
    assert_eq!(admission.plan.decision, "pass");
    let admission_ref = crate::codec::canonical_hash(&admission.receipt_value).expect("worker admission ref");
    let execution_request = job_execution_request_value(ExecutionRequestValueInput {
        job_ref: &installed.job_ref,
        admission_ref: &admission_ref,
        stage_ids: &admission.plan.stage_order,
        target_peer: "peer:b",
        storage_profile_ref: &test_ref("worker-storage-profile"),
        cache_profile_ref: &test_ref("worker-cache-profile"),
        chunk_profile_ref: &test_ref("worker-chunk-profile"),
        policy_refs: &[test_ref("worker-admission-policy")],
        capability_refs: std::slice::from_ref(&context_ref),
        resource_refs: &resource_refs,
    })
    .expect("worker execution request");
    let execution_request_ref = crate::codec::canonical_hash(&execution_request).expect("worker execution request ref");
    debug_assert!(!execution_request_ref.is_empty());
    FlowParts {
        context_ref,
        resource_refs,
        admission,
        admission_ref,
        execution_request,
        execution_request_ref,
    }
}

pub(crate) fn request_parts(installed: &JobInstall, sync_ref: &str, flow: &FlowParts) -> RequestParts {
    let peer_bootstrap_ref = test_ref("worker-peer-bootstrap");
    let identity_ref = test_ref("worker-node-identity");
    let evidence_refs = vec![
        sync_ref.to_string(),
        flow.admission_ref.clone(),
        flow.execution_request_ref.clone(),
        peer_bootstrap_ref.clone(),
        identity_ref.clone(),
    ];
    let worker_request = job_worker_request_value(WorkerRequestValueInput {
        job_ref: &installed.job_ref,
        target_peer: "peer:b",
        stage_ids: &flow.admission.plan.stage_order,
        sync_ref,
        admission_ref: &flow.admission_ref,
        execution_request_ref: &flow.execution_request_ref,
        authority_refs: std::slice::from_ref(&flow.context_ref),
        resource_refs: &flow.resource_refs,
        peer_bootstrap_refs: std::slice::from_ref(&peer_bootstrap_ref),
        node_identity_refs: std::slice::from_ref(&identity_ref),
        evidence_refs: &evidence_refs,
    })
    .expect("worker request");
    debug_assert_eq!(evidence_refs.len(), 5);
    debug_assert!(!sync_ref.is_empty());
    RequestParts {
        peer_bootstrap_ref,
        identity_ref,
        evidence_refs,
        worker_request,
    }
}

pub(crate) fn worker_fixture(name: &str) -> WorkerFixture {
    let root = temp_dir(name);
    let source = root.join("source");
    let target = root.join("target");
    let ledger = root.join("worker-ledger");
    let seed = seed_artifacts(&source);
    let installed_job = seed_graph(&source, &seed);
    let sync_ref = synced_ref(&source, &target, &installed_job, &seed);
    let flow = flow_parts(&target, &installed_job, &sync_ref);
    let request = request_parts(&installed_job, &sync_ref, &flow);
    let (delivery, delivery_log) =
        deliver_worker_request(&root.join("transport"), &request.worker_request, "peer:b", true);
    let FlowParts {
        context_ref,
        resource_refs,
        admission,
        admission_ref,
        execution_request,
        execution_request_ref,
    } = flow;
    let RequestParts {
        peer_bootstrap_ref,
        identity_ref,
        evidence_refs,
        worker_request,
    } = request;
    debug_assert!(!name.is_empty());
    debug_assert!(!sync_ref.is_empty());
    WorkerFixture {
        root,
        source,
        target,
        ledger,
        installed_job,
        admission,
        sync_ref,
        admission_ref,
        execution_request_ref,
        execution_request,
        context_ref,
        resource_refs,
        peer_bootstrap_ref,
        identity_ref,
        evidence_refs,
        worker_request,
        delivery,
        delivery_log,
    }
}

pub(crate) fn deliver_worker_request(
    transport_root: &FilePath,
    request_value: &IoValue,
    target_peer: &str,
    replayable: bool,
) -> (crate::meshspace::Delivery, crate::meshspace::DeliveryLog) {
    // These are incoming receiver fixtures, not sender admission evidence.
    let request = parse_job_worker_request_value(request_value).expect("worker request");
    let envelope =
        crate::meshspace::meshbody::wire::craft::incoming_envelope_fixture(crate::meshspace::EnvelopeInput {
            from_peer: "peer:a".to_owned(),
            from_actor: "source-worker".to_owned(),
            to_peer: target_peer.to_owned(),
            topic: "molten.job.worker".to_owned(),
            operation: crate::meshspace::Operation::Message,
            payload: request_value.clone(),
            content_refs: Vec::new(),
            capability_refs: request.authority_refs,
            evidence_refs: request.evidence_refs,
        })
        .expect("worker envelope");
    crate::meshspace::meshbody::ingress::emit::incoming_publish_fixture(transport_root, &envelope, "peer:a")
        .expect("publish worker request");
    let delivery = crate::meshspace::deliver_local_gossip(transport_root, crate::meshspace::LocalGossipDelivery {
        topic: "molten.job.worker",
        envelope_ref: &envelope.envelope_ref,
        receiver_peer: target_peer,
    })
    .expect("deliver worker request");
    let replayability = if replayable {
        crate::meshspace::Replayability::Replayable
    } else {
        crate::meshspace::Replayability::NonReplayable
    };
    let delivery_log =
        crate::meshspace::delivery_log(std::slice::from_ref(&delivery), replayability).expect("worker delivery log");
    debug_assert!(!target_peer.is_empty());
    debug_assert!(!envelope.envelope_ref.is_empty());
    (delivery, delivery_log)
}

/// A passing local worker schedule receipt that binds the worker receipt, result, outputs, and
/// stage receipts.
pub(crate) fn local_schedule_receipt(
    fixture: &WorkerFixture,
    request: &JobWorkerRequest,
    worker: &JobWorkerExecution,
) -> JobWorkerScheduleReceipt {
    let mut refs = fixture.evidence_refs.clone();
    refs.push(worker.receipt_ref.clone());
    refs.push(worker.result.result_ref.clone());
    refs.extend(worker.result.output_refs.iter().cloned());
    for (_, receipt_ref) in &worker.result.stage_receipt_refs {
        refs.push(receipt_ref.clone());
    }
    let no_diagnostics = Vec::<String>::new();
    let schedule_value = job_worker_schedule_receipt_value(WorkerScheduleReceiptValueInput {
        operation: "worker-schedule-local",
        decision: JOB_DECISION_PASS,
        job_ref: &fixture.installed_job.job_ref,
        request_ref: &request.request_ref,
        queue_key: "queue:job-worker-proof",
        lease_key: "lock:job-worker-proof",
        worker_session: "worker-proof",
        coordination_report_ref: &test_ref("schedule-coordination-report"),
        enqueue_receipt_ref: Some(&test_ref("schedule-enqueue")),
        enqueue_duplicate_receipt_ref: Some(&test_ref("schedule-enqueue-duplicate")),
        dequeue_receipt_ref: Some(&test_ref("schedule-dequeue")),
        lease_receipt_ref: Some(&test_ref("schedule-lease")),
        release_receipt_ref: Some(&test_ref("schedule-release")),
        token_ref: Some(&test_ref("schedule-token")),
        worker_receipt_ref: Some(&worker.receipt_ref),
        result_ref: Some(&worker.result.result_ref),
        diagnostics: &no_diagnostics,
        refs: &refs,
        checks: &[("worker-result-bound", "pass")],
    })
    .expect("schedule receipt value");
    let receipt = parse_job_worker_schedule_receipt_value(&schedule_value).expect("schedule receipt");
    debug_assert_eq!(receipt.decision, JOB_DECISION_PASS);
    debug_assert!(!refs.is_empty());
    receipt
}
