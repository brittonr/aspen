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

use super::*;

mod act;
mod child;
// The loopback benchmark harness (task 15) lives beside the fast-path shell and drives this
// module's cluster, so it mounts here.
#[path = "../../../fastpath/bench/mod.rs"]
mod bench;
mod cluster;
mod codec;
mod scenarios;

mod support;
mod turn;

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
        let failure = crate::codec::record("fastpath-live-child-failure-v1", vec![
            crate::codec::string(error.to_string()),
        ]);
        let _recorded = write_value(&cluster::failure_path(&run_directory, &node_id), &failure);
        panic!("fast-path live replica child {node_id} failed: {error}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum NodeFileKind {
    Snapshot,
    FastEndpoint,
}

impl NodeFileKind {
    const fn suffix(self) -> &'static str {
        match self {
            Self::Snapshot => "fastpath-state",
            Self::FastEndpoint => "fast-endpoint",
        }
    }
}

struct PutKey<'a>(&'a str);
struct WaitGoal<'a>(&'a str);

fn node_file(run_directory: &std::path::Path, node_id: &str, kind: NodeFileKind) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-{}.preserves", kind.suffix()))
}

fn invocation() -> crate::failures::Result<Option<(String, std::path::PathBuf, ChildMode)>> {
    child_invocation(&VOTERS, "fast-path live child")
}
