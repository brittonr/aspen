//! Distinct-process live tests of the supervised consensus fast path (operator decision D1).
//!
//! Each test spawns three or five child processes of this test binary. Every child runs a real
//! `ScopedLiveReplica` over its own Redb root and the loopback Iroh Raft transport, with the
//! supervised fast-path service beside it over the fast-path ALPN, its own fast-acceptance table,
//! and a route that always attempts the fast path. Only the experimental loopback-harness
//! selection runs the service live; it exists only where `molten-fastpath-core/test-fixtures`
//! compiles it, so this module does too. The disabled descriptor and a run without any service
//! are the default-off references, and every production selection still denies.
//!
//! The parent drives each child through numbered command files and waits on each child's
//! published canonical state (`codec/`), never on elapsed time alone; every wait and every child
//! loop is bounded and fails closed. The children step their replicas only on events and
//! commands: no election or heartbeat timer fires on its own.
//!
//! Scenarios (`scenarios/`): fast and original paths converging, with a reordered and a forged
//! fast frame refused (`converge`); a disabled descriptor matching an unshelled base run's
//! canonical evidence with zero fast frames (`equivalence`); a minority partition and its heal,
//! a proposer crash after a fast reply with the recovery marker gating new-view work, and a
//! durable restart of the fast-acceptance table (`faults`); stale-term, stale-epoch, foreign, and
//! non-leader frames fenced (`fencing`); and fast-path loss with base availability retained at
//! three replicas, and the fast path surviving one loss at five (`availability`).
//!
//! Non-claims: loopback distinct-process evidence is not cross-host, not production, and not a
//! performance or benefit claim. No child admits production.

#![cfg_attr(molten_nightly, allow(
    tigerstyle::non_trait_imports,
    tigerstyle::path_segment_repetition,
    reason = "the harness names the base replica, the fast-path shell, and their wire explicitly"
))]

use super::*;

mod act;
mod child;
// The loopback benchmark harness (task 15) lives beside the fast-path shell and drives this
// module's cluster, so it mounts here.
#[path = "../../../fastpath/bench/mod.rs"]
mod bench;
mod cluster;
#[path = "codec/decode.rs"]
mod decode;
#[path = "codec/observe.rs"]
mod observe;
mod profile;
#[path = "codec/script.rs"]
mod script;
#[path = "codec/state.rs"]
mod state;
mod turn;
mod wire;

#[path = "scenarios/availability.rs"]
mod availability;
#[path = "scenarios/converge.rs"]
mod converge;
#[path = "scenarios/equivalence.rs"]
mod equivalence;
#[path = "scenarios/faults.rs"]
mod faults;
#[path = "scenarios/fencing.rs"]
mod fencing;
#[path = "scenarios/restart.rs"]
mod restart;
#[path = "scenarios/steps.rs"]
mod steps;

const REPLICA_CHILD_TEST_FILTER: &str = "fabric_consistency::raft::live_process::fastpath::replica_child";
/// The static voters of a five-voter run; a three-voter run takes the first three.
const VOTERS: [&str; FIVE_STATIC_VOTERS] = [
    super::super::tests::NODE_A,
    super::super::tests::NODE_B,
    super::super::tests::NODE_C,
    super::super::tests::NODE_D,
    super::super::tests::NODE_E,
];

/// The entry point of every child process; a no-op in the parent test run.
#[test]
fn replica_child() {
    let Some((node_id, run_directory, mode)) = invocation().expect("fast-path live child invocation") else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("fast-path live child Tokio runtime");
    if let Err(error) = runtime.block_on(child::run(node_id.clone(), run_directory.clone(), mode)) {
        let failure = crate::preserves_rail::record("fastpath-live-child-failure-v1", vec![
            crate::preserves_rail::string(error.to_string()),
        ]);
        let _recorded = write_value(&cluster::failure_path(&run_directory, &node_id), &failure);
        panic!("fast-path live replica child {node_id} failed: {error}");
    }
}

fn invocation() -> crate::error::Result<Option<(String, std::path::PathBuf, ChildMode)>> {
    let Some(node_id) = std::env::var_os(CHILD_NODE_ENV) else {
        return Ok(None);
    };
    let node_id = node_id
        .into_string()
        .map_err(|_| crate::error::Failure::invalid_harness("fast-path live child node ID is not UTF-8"))?;
    if !VOTERS.contains(&node_id.as_str()) {
        return Err(crate::error::Failure::invalid_harness("fast-path live child is outside static membership"));
    }
    let run_directory = std::env::var_os(CHILD_RUN_DIRECTORY_ENV)
        .ok_or_else(|| crate::error::Failure::invalid_harness("fast-path live child is missing its run directory"))?;
    let mode = match std::env::var(CHILD_MODE_ENV).as_deref() {
        Ok("fresh") => ChildMode::Fresh,
        Ok("recover") => ChildMode::Recover,
        _ => return Err(crate::error::Failure::invalid_harness("fast-path live child mode is absent or invalid")),
    };
    Ok(Some((node_id, std::path::PathBuf::from(run_directory), mode)))
}
