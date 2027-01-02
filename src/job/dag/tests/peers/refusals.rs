//! Worker delivery denials: missing authority or admission, a denied admission, a stale sync, a
//! target mismatch, and a missing target artifact.

use super::*;

#[test]
fn worker_denies_missing_authority_stale_sync_target_mismatch_and_missing_artifact() {
    let fixture = worker_fixture("job-worker-deny");

    assert_missing_authority(&fixture);
    assert_missing_admission(&fixture);
    assert_denied_admission(&fixture);
    assert_stale_sync(&fixture);
    assert_target_mismatch(&fixture);
    assert_missing_artifact(&fixture);
}

fn assert_missing_authority(fixture: &WorkerFixture) {
    let request = job_worker_request_value(WorkerRequestValueInput {
        job_ref: &fixture.installed_job.job_ref,
        target_peer: "peer:b",
        stage_ids: &fixture.admission.plan.stage_order,
        sync_ref: &fixture.sync_ref,
        admission_ref: &fixture.admission_ref,
        execution_request_ref: &fixture.execution_request_ref,
        authority_refs: &[],
        resource_refs: &fixture.resource_refs,
        peer_bootstrap_refs: std::slice::from_ref(&fixture.peer_bootstrap_ref),
        node_identity_refs: std::slice::from_ref(&fixture.identity_ref),
        evidence_refs: &fixture.evidence_refs,
    })
    .expect("missing authority worker request");
    let (delivery, log) =
        deliver_worker_request(&fixture.root.join("missing-authority-transport"), &request, "peer:b", true);
    let denied = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("missing-authority-storage"),
        cache_root: &fixture.root.join("missing-authority-cache"),
        chunk_root: &fixture.root.join("missing-authority-chunks"),
        delivery: &delivery,
        delivery_log: Some(&log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: None,
    })
    .expect("missing authority denial");
    assert_eq!(denied.result.decision, "deny");
    assert!(denied.execution.is_none());
    assert!(denied.result.diagnostics.iter().any(|diagnostic| diagnostic.contains("authority")));
}

fn assert_missing_admission(fixture: &WorkerFixture) {
    let missing_admission_ref = test_ref("missing-worker-admission");
    let request = job_worker_request_value(WorkerRequestValueInput {
        job_ref: &fixture.installed_job.job_ref,
        target_peer: "peer:b",
        stage_ids: &fixture.admission.plan.stage_order,
        sync_ref: &fixture.sync_ref,
        admission_ref: &missing_admission_ref,
        execution_request_ref: &fixture.execution_request_ref,
        authority_refs: std::slice::from_ref(&fixture.context_ref),
        resource_refs: &fixture.resource_refs,
        peer_bootstrap_refs: std::slice::from_ref(&fixture.peer_bootstrap_ref),
        node_identity_refs: std::slice::from_ref(&fixture.identity_ref),
        evidence_refs: &[
            fixture.sync_ref.clone(),
            missing_admission_ref.clone(),
            fixture.execution_request_ref.clone(),
        ],
    })
    .expect("missing admission worker request");
    let (delivery, log) =
        deliver_worker_request(&fixture.root.join("missing-admission-transport"), &request, "peer:b", true);
    let denied = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("missing-admission-storage"),
        cache_root: &fixture.root.join("missing-admission-cache"),
        chunk_root: &fixture.root.join("missing-admission-chunks"),
        delivery: &delivery,
        delivery_log: Some(&log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: None,
    })
    .expect("missing admission denial");
    assert_eq!(denied.result.decision, "deny");
    assert!(denied.execution.is_none());
    assert!(denied.result.diagnostics.iter().any(|diagnostic| diagnostic.contains("admission receipt hashes")));
}

fn assert_denied_admission(fixture: &WorkerFixture) {
    let request_value = job_admission_request_value(AdmissionRequestValueInput {
        job_ref: &fixture.installed_job.job_ref,
        sync_ref: &fixture.sync_ref,
        stage_ids: &[],
        target_peer: "peer:b",
        policy_refs: &[],
        capability_refs: &[],
        evidence_refs: &[],
        resource_refs: &[],
    })
    .expect("denied admission request");
    let admission = admission_loopback(&fixture.target, &request_value).expect("denied admission");
    assert_eq!(admission.plan.decision, "deny");
    let admission_ref = crate::codec::canonical_hash(&admission.receipt_value).expect("denied admission ref");
    let execution_request = job_execution_request_value(ExecutionRequestValueInput {
        job_ref: &fixture.installed_job.job_ref,
        admission_ref: &admission_ref,
        stage_ids: &admission.plan.stage_order,
        target_peer: "peer:b",
        storage_profile_ref: &test_ref("denied-worker-storage-profile"),
        cache_profile_ref: &test_ref("denied-worker-cache-profile"),
        chunk_profile_ref: &test_ref("denied-worker-chunk-profile"),
        policy_refs: &[],
        capability_refs: &[],
        resource_refs: &[],
    })
    .expect("denied execution request");
    let execution_request_ref = crate::codec::canonical_hash(&execution_request).expect("denied execution ref");
    let worker_request = job_worker_request_value(WorkerRequestValueInput {
        job_ref: &fixture.installed_job.job_ref,
        target_peer: "peer:b",
        stage_ids: &admission.plan.stage_order,
        sync_ref: &fixture.sync_ref,
        admission_ref: &admission_ref,
        execution_request_ref: &execution_request_ref,
        authority_refs: &[],
        resource_refs: &[],
        peer_bootstrap_refs: std::slice::from_ref(&fixture.peer_bootstrap_ref),
        node_identity_refs: std::slice::from_ref(&fixture.identity_ref),
        evidence_refs: &[
            fixture.sync_ref.clone(),
            admission_ref.clone(),
            execution_request_ref.clone(),
        ],
    })
    .expect("denied worker request");
    let (delivery, log) =
        deliver_worker_request(&fixture.root.join("denied-admission-transport"), &worker_request, "peer:b", true);
    let denied = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("denied-admission-storage"),
        cache_root: &fixture.root.join("denied-admission-cache"),
        chunk_root: &fixture.root.join("denied-admission-chunks"),
        delivery: &delivery,
        delivery_log: Some(&log),
        admission_receipt_value: &admission.receipt_value,
        execution_request_value: &execution_request,
        ledger_root: None,
    })
    .expect("denied worker");
    assert_eq!(denied.result.decision, "deny");
    assert!(denied.execution.is_none());
}

fn assert_stale_sync(fixture: &WorkerFixture) {
    let stale_sync = test_ref("stale-sync");
    let request = job_worker_request_value(WorkerRequestValueInput {
        job_ref: &fixture.installed_job.job_ref,
        target_peer: "peer:b",
        stage_ids: &fixture.admission.plan.stage_order,
        sync_ref: &stale_sync,
        admission_ref: &fixture.admission_ref,
        execution_request_ref: &fixture.execution_request_ref,
        authority_refs: std::slice::from_ref(&fixture.context_ref),
        resource_refs: &fixture.resource_refs,
        peer_bootstrap_refs: std::slice::from_ref(&fixture.peer_bootstrap_ref),
        node_identity_refs: std::slice::from_ref(&fixture.identity_ref),
        evidence_refs: &[
            stale_sync.clone(),
            fixture.admission_ref.clone(),
            fixture.execution_request_ref.clone(),
        ],
    })
    .expect("stale sync request");
    let (delivery, log) = deliver_worker_request(&fixture.root.join("stale-sync-transport"), &request, "peer:b", true);
    let denied = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("stale-storage"),
        cache_root: &fixture.root.join("stale-cache"),
        chunk_root: &fixture.root.join("stale-chunks"),
        delivery: &delivery,
        delivery_log: Some(&log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: None,
    })
    .expect("stale denial");
    assert_eq!(denied.result.decision, "deny");
    assert!(denied.execution.is_none());
    assert!(denied.result.diagnostics.iter().any(|diagnostic| diagnostic.contains("sync ref")));
}

fn assert_target_mismatch(fixture: &WorkerFixture) {
    let envelope =
        crate::meshspace::meshbody::wire::craft::incoming_envelope_fixture(crate::meshspace::EnvelopeInput {
            from_peer: "peer:a".to_string(),
            from_actor: "source-worker".to_string(),
            to_peer: "peer:c".to_string(),
            topic: "molten.job.worker".to_string(),
            operation: crate::meshspace::Operation::Message,
            payload: fixture.worker_request.clone(),
            content_refs: Vec::new(),
            capability_refs: vec![fixture.context_ref.clone()],
            evidence_refs: fixture.evidence_refs.clone(),
        })
        .expect("target mismatch envelope");
    crate::meshspace::meshbody::ingress::emit::incoming_publish_fixture(
        &fixture.root.join("target-mismatch-transport"),
        &envelope,
        "peer:a",
    )
    .expect("publish mismatch");
    let delivery = crate::meshspace::deliver_local_gossip(
        &fixture.root.join("target-mismatch-transport"),
        crate::meshspace::LocalGossipDelivery {
            topic: "molten.job.worker",
            envelope_ref: &envelope.envelope_ref,
            receiver_peer: "peer:c",
        },
    )
    .expect("deliver mismatch");
    let log =
        crate::meshspace::delivery_log(std::slice::from_ref(&delivery), crate::meshspace::Replayability::Replayable)
            .expect("mismatch delivery log");
    let denied = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("target-mismatch-storage"),
        cache_root: &fixture.root.join("target-mismatch-cache"),
        chunk_root: &fixture.root.join("target-mismatch-chunks"),
        delivery: &delivery,
        delivery_log: Some(&log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: None,
    })
    .expect("target mismatch denial");
    assert_eq!(denied.result.decision, "deny");
    assert!(denied.execution.is_none());
}

fn assert_missing_artifact(fixture: &WorkerFixture) {
    let denied = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.root.join("empty-target"),
        storage_root: &fixture.root.join("missing-artifact-storage"),
        cache_root: &fixture.root.join("missing-artifact-cache"),
        chunk_root: &fixture.root.join("missing-artifact-chunks"),
        delivery: &fixture.delivery,
        delivery_log: Some(&fixture.delivery_log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: None,
    })
    .expect("missing target artifact denial");
    assert_eq!(denied.result.decision, "deny", "{:?}", denied.result.diagnostics);
    assert!(
        denied.execution.as_ref().is_some_and(|execution| execution.run.is_none()),
        "{:?}",
        denied.result.diagnostics
    );
}
