//! Positive and planted-negative verification for `PooledTransferDriver` over
//! handle-rooted durable `/iroh-bytes/4` streaming and strict post-submission uncertainty.

#[path = "../mesh/fixture.rs"]
mod fixture;

use super::*;

// r[verify molten.content_replication.live_pooled_mesh_transfer]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pooled_transfer_repairs_large_blob_and_preserves_verified_commit_across_later_stream_drop() {
    let mut cluster = fixture::PooledClusterHarness::start("repair-and-post-commit-drop", 1).await;
    let (mut facts, mut effects) = fixture::pooled_facts_and_effects(&cluster.manifest);

    // Arm a stream drop AFTER caller already holds the Bao-verified durable commit receipt.
    cluster.adapter.arm_fault(PooledTransferFault::DropStreamAfterVerifiedCommitReceipt);
    let outcome = cluster.run_reconcile(&mut facts, &mut effects);
    assert_eq!(outcome.receipt.decision, ReceiptDecision::Complete);
    assert_eq!(outcome.status.verified_replicas, DEFAULT_REPLICAS);
    assert!(outcome.status.under_replicated.is_empty());
    assert_eq!(cluster.adapter.records().len(), 1);
    let record = &cluster.adapter.records()[0];
    assert_eq!(record.classification.delivery_outcome, molten_core::fabric_transport::DeliveryOutcome::Delivered);
    assert!(record.classification.is_durable_repair_verified);
    assert!(!record.classification.requires_durable_reconciliation);

    // Verify Node B durably persisted byte-identical >1 MiB content surviving a fresh handle reopen.
    let reopened_b = crate::node_state::DirectoryRoot::open_existing(&cluster.dir_b).expect("reopen B");
    let reopened_store_b = crate::blocks::PersistentBlobStore::from_root(
        reopened_b.chunk_store().expect("reopened chunk store B"),
        crate::blocks::DEFAULT_MAX_BLOB_BYTES as u64,
    )
    .expect("reopened store B");
    assert_eq!(
        reopened_store_b
            .get_verified(&cluster.content_ref, Some(cluster.payload.len() as u64))
            .expect("readback B"),
        cluster.payload
    );

    cluster.shutdown().await;
}

// r[verify molten.content_replication.live_pooled_mesh_transfer]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pre_effect_denial_is_not_delivered_while_transport_ack_only_and_lost_ack_are_uncertain_until_reconciled() {
    assert_pre_effect_denial_is_not_delivered().await;
    assert_transport_ack_only_is_uncertain().await;
    assert_lost_final_ack_reconciles_before_retry().await;
}

async fn assert_pre_effect_denial_is_not_delivered() {
    let mut pre_cluster = fixture::PooledClusterHarness::start("pre-effect-denial", 2).await;
    let (mut pre_facts, mut pre_effects) = fixture::pooled_facts_and_effects(&pre_cluster.manifest);
    pre_cluster.adapter.arm_fault(PooledTransferFault::PreDialAdmissionDenied);
    let pre_outcome = pre_cluster.run_reconcile(&mut pre_facts, &mut pre_effects);
    assert_eq!(pre_outcome.receipt.decision, ReceiptDecision::Partial);
    assert_eq!(pre_outcome.status.under_replicated, vec![pre_cluster.content_ref.clone()]);
    assert_eq!(pre_effects.durable.history[0].outcome, OperationOutcome::Failed);
    assert_eq!(pre_cluster.adapter.wire_transfer_attempts(), 0);
    assert_eq!(
        pre_cluster.adapter.records()[0].classification.delivery_outcome,
        molten_core::fabric_transport::DeliveryOutcome::NotDelivered
    );
    assert!(!pre_cluster.adapter.records()[0].classification.requires_durable_reconciliation);
    assert!(!pre_cluster.provider_b.contains_verified_blob(&pre_cluster.content_ref).expect("B absent"));
    pre_cluster.shutdown().await;
}

async fn assert_transport_ack_only_is_uncertain() {
    let mut ack_cluster = fixture::PooledClusterHarness::start("transport-ack-only", 3).await;
    let (mut ack_facts, mut ack_effects) = fixture::pooled_facts_and_effects(&ack_cluster.manifest);
    ack_cluster.adapter.arm_fault(PooledTransferFault::TransportAckOnlyWithoutDurableCommit);
    let ack_outcome = ack_cluster.run_reconcile(&mut ack_facts, &mut ack_effects);
    assert_eq!(ack_outcome.receipt.decision, ReceiptDecision::Partial);
    assert_eq!(ack_outcome.status.under_replicated, vec![ack_cluster.content_ref.clone()]);
    assert_eq!(ack_effects.durable.history[0].outcome, OperationOutcome::Uncertain);
    let ack_class = &ack_cluster.adapter.records()[0].classification;
    assert_eq!(ack_class.delivery_outcome, molten_core::fabric_transport::DeliveryOutcome::Uncertain);
    assert!(!ack_class.is_durable_repair_verified);
    assert!(ack_class.requires_durable_reconciliation);
    assert_eq!(
        ack_class.compact_ack_verdict.and_then(|v| v.boundary),
        Some(molten_core::fabric_transport::AckBoundaryClaim::TransportWriteOnly)
    );
    ack_cluster.shutdown().await;
}

async fn assert_lost_final_ack_reconciles_before_retry() {
    let mut lost_cluster = fixture::PooledClusterHarness::start("lost-ack-reconcile", 4).await;
    let (mut lost_facts, mut lost_effects) = fixture::pooled_facts_and_effects(&lost_cluster.manifest);
    lost_cluster.adapter.arm_fault(PooledTransferFault::DropFinalAckAfterReceiverCommit);
    let lost_outcome = lost_cluster.run_reconcile(&mut lost_facts, &mut lost_effects);
    assert_eq!(lost_outcome.receipt.decision, ReceiptDecision::Partial);
    assert_eq!(lost_outcome.status.under_replicated, vec![lost_cluster.content_ref.clone()]);
    assert_eq!(lost_effects.durable.history[0].outcome, OperationOutcome::Uncertain);
    assert_eq!(lost_cluster.adapter.wire_transfer_attempts(), 1);
    assert!(lost_cluster.adapter.reconciliation().is_blocked_pending_reconciliation(PeerObjectTarget {
        target_peer: "peer-b",
        content_ref: &lost_cluster.content_ref,
    }));
    assert!(lost_cluster.provider_b.contains_verified_blob(&lost_cluster.content_ref).expect("B committed"));

    let pending_action = lost_outcome.plan.actions[0].clone();
    let blind_retry = lost_cluster.adapter.fetch(&pending_action).expect("blind retry held uncertain");
    assert!(matches!(blind_retry, TransferOutcome::Uncertain(_)));
    assert_eq!(lost_cluster.adapter.wire_transfer_attempts(), 1, "blind automatic retry must be blocked");

    let content_ref = lost_cluster.content_ref.clone();
    let target = PeerObjectTarget {
        target_peer: "peer-b",
        content_ref: &content_ref,
    };
    let resolution =
        lost_cluster.adapter.reconcile_uncertain_receiver(target).expect("reconcile durable receiver state");
    assert!(
        matches!(
            resolution,
            DurableReconciliationOutcome::AlreadyDurablyPresent { verified_bytes, .. }
                if verified_bytes == lost_cluster.payload.len() as u64
        ),
        "expected AlreadyDurablyPresent, got {resolution:?}"
    );
    assert!(!lost_cluster.adapter.reconciliation().is_blocked_pending_reconciliation(target));

    let reconciled_outcome = lost_cluster.run_reconcile(&mut lost_facts, &mut lost_effects);
    assert_eq!(reconciled_outcome.receipt.decision, ReceiptDecision::Complete);
    assert_eq!(reconciled_outcome.status.verified_replicas, DEFAULT_REPLICAS);
    assert!(reconciled_outcome.status.under_replicated.is_empty());
    assert_eq!(lost_cluster.adapter.wire_transfer_attempts(), 1, "zero redundant transfers after reconciliation");
    lost_cluster.shutdown().await;
}
