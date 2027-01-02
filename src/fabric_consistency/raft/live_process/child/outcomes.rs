use super::*;

pub(in super::super) async fn poll_event(
    ingress: &mut ReplicaIngressPump,
) -> crate::failures::Result<Option<ReceivedReplicaEvent>> {
    tokio::select! {
        result = ingress.next() => result.map(Some),
        () = tokio::time::sleep(std::time::Duration::from_millis(EVENT_POLL_MILLISECONDS)) => Ok(None),
    }
}

pub(super) fn has_read_outcome(outcome: &ReplicaExecutionOutcome) -> bool {
    matches!(outcome, ReplicaExecutionOutcome::Applied(applied)
        if applied.observations.iter().any(|observation| observation.kind == ReplicaEffectKind::ReadOutcome))
}

pub(in super::super) fn require_applied(outcome: ReplicaExecutionOutcome) -> crate::failures::Result<()> {
    match outcome {
        ReplicaExecutionOutcome::Applied(_) => Ok(()),
        ReplicaExecutionOutcome::Denied { diagnostic, .. } => {
            Err(crate::failures::Failure::invalid_harness(format!("distinct-process turn denied: {diagnostic}")))
        }
        ReplicaExecutionOutcome::Failed(failed) => Err(crate::failures::Failure::invalid_harness(format!(
            "distinct-process effect {} failed: {}",
            failed.failed_kind.as_str(),
            failed.diagnostic
        ))),
    }
}

pub(super) fn secret_byte(node_id: &str) -> crate::failures::Result<u8> {
    match node_id {
        super::super::super::tests::NODE_A => Ok(NODE_A_SECRET_BYTE),
        super::super::super::tests::NODE_B => Ok(NODE_B_SECRET_BYTE),
        super::super::super::tests::NODE_C => Ok(NODE_C_SECRET_BYTE),
        _ => Err(crate::failures::Failure::invalid_harness("child secret requested outside static membership")),
    }
}

pub(super) async fn begin_quorum_loss(
    node: &mut crate::fabric_consistency::raft::live_cluster::Node,
    run_directory: &std::path::Path,
) -> crate::failures::Result<()> {
    write_signal(&run_directory.join(PARTITION_FILE), "partition")?;
    require_applied(
        node.service
            .handle_event(ReplicaEvent::Propose {
                request_ref: super::super::super::tests::test_ref(QUORUM_LOSS_REQUEST_LABEL),
                command_ref: super::super::super::tests::test_ref("distinct-process-quorum-loss-command"),
                command_schema_ref: super::super::super::tests::test_ref("live-cluster-command-schema"),
            })
            .await,
    )?;
    debug_assert!(run_directory.join(PARTITION_FILE).is_file());
    debug_assert!(!node.service.state().node_id.is_empty());
    require_applied(
        node.service
            .handle_event(ReplicaEvent::Read {
                request_ref: super::super::super::tests::test_ref("distinct-process-quorum-loss-read"),
                mode: crate::fabric_consistency::ReadMode::Linearizable,
            })
            .await,
    )
}
