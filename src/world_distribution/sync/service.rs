use molten_core::world_distribution::*;

use crate::dag_sync::DagAuthorityPort;
use crate::dag_sync::DagContentVerificationPort;
use crate::dag_sync::DagObservationPort;
use crate::dag_sync::DagProgressPort;
use crate::dag_sync::DagReceiptPort;
use crate::dag_sync::DagResourcePort;
use crate::dag_sync::DagTransportPort;

pub trait WorldDistributionReceiptPort {
    fn publish_world_distribution_receipt(
        &mut self,
        receipt: &super::CanonicalReplicaEntry,
    ) -> crate::failures::Result<()>;
}

pub struct ReplicaSyncPorts<'a, A, R, T, C, P, O, E, W> {
    pub dag: crate::dag_sync::GraphTransferPorts<'a, A, R, T, C, P, O, E>,
    pub receipts: &'a mut W,
}

#[derive(Debug, Clone)]
pub struct ReplicaSyncOutcome {
    pub initial_plan: ReplicaBundlePlan,
    pub dag: crate::dag_sync::GraphTransferOutcome,
    pub complete: bool,
    pub missing: Vec<ReplicaObjectRef>,
    pub activation_authorized: bool,
    pub canonical_receipt: super::CanonicalReplicaEntry,
}

// r[impl molten.world_distribution.closure]
// r[impl molten.world_distribution.partial]
pub fn run_replica_sync<A, R, T, C, P, O, E, W>(
    projection: &ReplicaDagProjection,
    context: &ReplicaSyncContext,
    ports: ReplicaSyncPorts<'_, A, R, T, C, P, O, E, W>,
) -> crate::failures::Result<ReplicaSyncOutcome>
where
    A: DagAuthorityPort,
    R: DagResourcePort,
    T: DagTransportPort,
    C: DagContentVerificationPort,
    P: DagProgressPort,
    O: DagObservationPort,
    E: DagReceiptPort,
    W: WorldDistributionReceiptPort,
{
    let initial_plan = plan_replica_bundle(projection, context).map_err(|issues| {
        crate::failures::Failure::invalid_harness(format!("world closure planning denied: {issues:?}"))
    })?;
    let dag = crate::dag_sync::run_graph_transfer(&projection.graph, initial_plan.request.clone(), ports.dag)?;
    if dag.plan.plan_ref != initial_plan.shared_plan.plan_ref {
        return Err(crate::failures::Failure::invalid_harness("world closure plan drifted before DAG synchronization"));
    }
    let missing = dag
        .receipt
        .missing
        .iter()
        .map(|object| {
            dag_object_to_replica(object, &projection.objects).ok_or_else(|| {
                crate::failures::Failure::invalid_harness("DAG receipt contains an untyped world object")
            })
        })
        .collect::<crate::failures::Result<Vec<_>>>()?;
    let is_complete = dag.receipt.decision == molten_core::dag_sync::GraphPullDecision::Complete && missing.is_empty();
    let completeness = if is_complete {
        super::SyncCompleteness::Complete
    } else {
        super::SyncCompleteness::Partial
    };
    let canonical_receipt = super::canonical_sync_receipt(
        &initial_plan,
        &dag.canonical_receipt.record_ref,
        completeness,
        crate::bounded::u64_from_usize(dag.receipt.verified, "world sync verified objects")?,
    )?;
    ports.receipts.publish_world_distribution_receipt(&canonical_receipt)?;
    debug_assert_eq!(dag.plan.plan_ref, initial_plan.shared_plan.plan_ref);
    debug_assert!(!canonical_receipt.record_ref.is_empty());
    Ok(ReplicaSyncOutcome {
        initial_plan,
        dag,
        complete: is_complete,
        missing,
        activation_authorized: false,
        canonical_receipt,
    })
}
