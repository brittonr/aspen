//! C3 (`unify-live-fabric-control-and-data-plane`) multi-process live Raft dynamic membership,
//! Multi-Raft isolation, single-member disk-loss rebuild, and replicated coordination failover
//! positive & planted-negative integration tests with canonical BLAKE3 receipts.

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.dynamic_membership_and_multiraft]
// r[verify molten.coordination.replicated_raft_backend]

#![forbid(unsafe_code)]

mod child;
mod live_coord;
mod raft_dynamic;
mod support;

/// Distinct OS child process entrypoint running a live Iroh+Redb `ReplicatedCoordinationBackend`.
/// Returns `Ok(())` immediately when invoked without the explicit child-config env var.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c3_distinct_process_raft_node_role() -> support::TestResult<()> {
    let Some(cfg_path) = std::env::var_os(child::CHILD_CONFIG_ENV) else {
        return Ok(());
    };
    child::run_child_raft_node(&std::path::PathBuf::from(cfg_path)).await
}
