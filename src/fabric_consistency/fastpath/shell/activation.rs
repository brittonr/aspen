//! Whether a started service may run the live fast path, and the node it opens when it may.
//!
//! Only an admitted composite under the experimental loopback harness selection runs live. That
//! selection exists only under `molten-fastpath-core/test-fixtures` (operator decision D1), so in
//! every other build this check refuses every decision and no fast-path state or traffic can exist.

type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Composite = molten_fastpath_core::acceleration::compose::AdmittedComposite;
type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;
type State = crate::fabric_consistency::raft::ReplicaState;

/// Why a started service runs no fast path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InactiveReason {
    /// Base-only, fallback-to-base, or denied: the decision admits no acceleration.
    NotAdmitted,
    /// Admitted under a model or simulation selection, which never runs live.
    SelectionNotLiveHarness,
    /// The composite names another acceleration, base, or membership than this replica runs.
    CompositeMismatch,
    /// The descriptor's fan-out bound cannot reach every replica.
    FanoutBelowReplicas,
    /// The live shell failed; its supervisor backs off before restarting it.
    ShellFailed,
    /// The live shell failed more often than its supervision policy allows; it never restarts.
    RestartBudgetExhausted,
    /// An operator rollback disabled the acceleration.
    RolledBack,
    /// The service drained or stopped; it takes no new submissions.
    Stopped,
}

/// What an admitted fast path binds when it opens: the replica's storage, the fast-path transport,
/// the routing port, and the proposal buffer.
pub(super) type Bound<'a, T, R, B> = (&'a molten_node_host::node_state::Scope, T, R, B);

/// The composite a live shell may run beside `state`, or why it must stay inactive.
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub(super) fn admitted_composite<'a>(
    decision: &'a Decision,
    descriptor: &Descriptor,
    state: &State,
) -> Result<&'a Composite, InactiveReason> {
    let Decision::Admitted(composite) = decision else {
        return Err(InactiveReason::NotAdmitted);
    };
    if !molten_fastpath_core::is_loopback_harness(composite.selection) {
        return Err(InactiveReason::SelectionNotLiveHarness);
    }
    let voters: std::collections::BTreeSet<String> = state.membership.voters.iter().cloned().collect();
    let is_mismatch = composite.membership != voters
        || composite.acceleration != descriptor.identity
        || composite.base != descriptor.base;
    if is_mismatch {
        return Err(InactiveReason::CompositeMismatch);
    }
    if !usize::try_from(descriptor.resources.max_fanout_per_attempt).is_ok_and(|bound| voters.len() <= bound) {
        return Err(InactiveReason::FanoutBelowReplicas);
    }
    Ok(composite)
}

/// The live node beside `state` over `bound`, or why the service stays inactive. Only an active
/// node opens the fast-acceptance table; an inactive outcome drops every bound port unused.
pub(super) fn activate<T, R: super::FastPathRouter, B: super::ProposalBuffer>(
    decision: &Decision,
    descriptor: &Descriptor,
    state: &State,
    bound: Bound<'_, T, R, B>,
) -> crate::failures::Result<Result<super::service::Active<T, R, B>, InactiveReason>> {
    let (storage, transport, router, buffer) = bound;
    let composite = match admitted_composite(decision, descriptor, state) {
        Ok(composite) => composite,
        Err(reason) => return Ok(Err(reason)),
    };
    let (durability, config, origin) = open_node(composite, state, descriptor, storage)?;
    let node = super::FastPathReplica::open(config, (durability, buffer, router), origin)?;
    Ok(Ok(super::service::Active {
        node,
        transport,
        send_failures: 0,
    }))
}

/// Open the fast-acceptance table and restore the node's last view from it.
fn open_node(
    composite: &Composite,
    state: &State,
    descriptor: &Descriptor,
    storage: &molten_node_host::node_state::Scope,
) -> crate::failures::Result<(super::RedbAcceptance, super::FastPathConfig, super::FastPathOrigin)> {
    let durability = super::RedbAcceptance::open(storage)?;
    let (view, records) = durability.restore()?;
    let config = super::FastPathConfig {
        node_id: state.node_id.clone(),
        group_binding_ref: state.profile.group_binding_ref.clone(),
        voters: composite.membership.clone(),
        quorums: composite.quorums,
        contract: descriptor.conflict_contract.clone(),
        resources: descriptor.resources,
        max_tracked_operations: super::MAX_TRACKED_OPERATIONS,
    };
    let origin = super::FastPathOrigin {
        view,
        records,
        observed_index: state.commit_index,
        fencing_epoch: state.profile.fencing_epoch,
        config_epoch: state.membership.config_epoch,
    };
    debug_assert!(!config.node_id.is_empty());
    debug_assert!(!config.voters.is_empty());
    Ok((durability, config, origin))
}
