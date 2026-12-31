//! Five distinct replica processes of the five-voter profile (`live-raft-static-5-v1`) over the
//! loopback live Raft transport. Node A is elected and commits with every voter; with D and E
//! crashed it still commits with A, B and C; with C crashed too it stops committing. Every process
//! then crashes, restarts from its own durable store, rejoins, and commits again.

#![cfg(test)]

use super::*;

mod ledger;
mod replica;

use ledger::*;

const FIVE_CHILD_TEST_FILTER: &str = "fabric_consistency::raft::live_process::quintet::distinct_five_voter_child";
const VOTERS: [&str; FIVE_STATIC_VOTERS] = [
    super::super::tests::NODE_A,
    super::super::tests::NODE_B,
    super::super::tests::NODE_C,
    super::super::tests::NODE_D,
    super::super::tests::NODE_E,
];
const COMMITTED_ALL_FILE: &str = "five-committed-all.preserves";
const MINORITY_DOWN_FILE: &str = "five-minority-down.preserves";
const COMMITTED_MAJORITY_FILE: &str = "five-committed-majority.preserves";
const MAJORITY_DOWN_FILE: &str = "five-majority-down.preserves";
const STALLED_FILE: &str = "five-stalled.preserves";
/// Request labels in proposal order: with every voter, with three voters, without a quorum, and
/// after the restart.
const ALL_VOTERS_REQUEST: &str = "five-voter-all-request";
const MAJORITY_REQUEST: &str = "five-voter-majority-request";
const NO_QUORUM_REQUEST: &str = "five-voter-no-quorum-request";
const RESTART_REQUEST: &str = "five-voter-restart-request";
/// Each phase waits out at most this many transport timeouts to dead peers.
const PHASE_POLL_LIMIT: usize = 12_000;

#[test]
fn distinct_five_voter_child() {
    let Some((node_id, run_directory, mode)) = five_child_invocation().expect("five-voter child invocation") else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("five-voter child Tokio runtime");
    runtime.block_on(replica::run(node_id, run_directory, mode)).expect("five-voter replica child");
}

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.fabric_consistency.live_raft]
#[test]
fn five_elect_commit_survive_two_crashes_stop_at_three_and_restart() {
    let workspace = crate::test_support::process_workspace("live-raft-five-process").expect("process workspace");
    let run_directory = workspace.to_path_buf();
    let executable = std::env::current_exe().expect("current test executable");
    let mut fresh = spawn_all(&executable, &run_directory, ChildMode::Fresh);
    let fresh_ids = fresh.iter().map(process::ChildGuard::id).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(fresh_ids.len(), VOTERS.len());
    wait_all(&run_directory, "ready");
    write_signal(&run_directory.join(START_FILE), "start").expect("start signal");

    let all = phase_receipt(&run_directory, COMMITTED_ALL_FILE);
    assert_eq!(all.completed[0], REQUEST_INDEX, "every voter commits the first request");
    for crashed in &mut fresh[3..] {
        crashed.crash().expect("crash D and E");
    }
    write_signal(&run_directory.join(MINORITY_DOWN_FILE), "minority-down").expect("minority signal");
    let majority = phase_receipt(&run_directory, COMMITTED_MAJORITY_FILE);
    assert_eq!(majority.completed[1], REQUEST_INDEX + 1, "two of five down still commits");
    assert_majority_quorum(&majority.commit_quorum_members);

    fresh[2].crash().expect("crash C");
    write_signal(&run_directory.join(MAJORITY_DOWN_FILE), "majority-down").expect("majority signal");
    let stalled = phase_receipt(&run_directory, STALLED_FILE);
    assert_eq!(stalled.role, ReplicaRole::Leader);
    assert_eq!(stalled.commit_index, REQUEST_INDEX + 1, "three of five down stops committing");
    assert_eq!(stalled.logged_no_quorum_index, REQUEST_INDEX + 2, "the request is logged, not committed");
    assert_eq!(stalled.completed[2], 0);

    for survivor in &mut fresh[..2] {
        survivor.crash().expect("crash A and B");
    }
    clear_five_phase_files(&run_directory).expect("restart phase cleanup");
    let mut recovered = spawn_all(&executable, &run_directory, ChildMode::Recover);
    let recovered_ids = recovered.iter().map(process::ChildGuard::id).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(recovered_ids.len(), VOTERS.len());
    assert!(fresh_ids.is_disjoint(&recovered_ids));
    wait_all(&run_directory, "ready");
    write_signal(&run_directory.join(RESTART_START_FILE), "restart-start").expect("restart signal");
    wait_all(&run_directory, "caught-up");
    let caught_up = VOTERS.map(|node_id| read_receipt(&caught_up_path(&run_directory, node_id)).expect("caught-up"));
    assert_restarted(&caught_up, &recovered_ids);
    write_signal(&run_directory.join(STOP_FILE), "stop").expect("stop signal");
    for child in &mut recovered {
        child
            .wait_success(std::time::Duration::from_secs(CHILD_TIMEOUT_SECONDS))
            .expect("clean recovered child exit");
    }
}

fn spawn_all(
    executable: &std::path::Path,
    run_directory: &std::path::Path,
    mode: ChildMode,
) -> [process::ChildGuard; FIVE_STATIC_VOTERS] {
    VOTERS.map(|node_id| {
        process::ChildGuard::spawn_entry(executable, run_directory, node_id, mode, FIVE_CHILD_TEST_FILTER)
            .expect("five-voter child")
    })
}

fn assert_majority_quorum(members: &[String]) {
    let distinct = members.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), members.len(), "duplicate commit acknowledgements");
    assert!(members.len() >= majority_of(FIVE_STATIC_VOTERS), "commit quorum {members:?}");
    assert!(members.iter().all(|member| VOTERS[..3].contains(&member.as_str())), "crashed voter in {members:?}");
}

/// After the restart every voter keeps the committed prefix and applies the restart request at the
/// same index. The uncommitted no-quorum request is either repaired away (a quorum lacked it) or
/// committed by the new leader, but every voter agrees on which.
fn assert_restarted(receipts: &[Participant], recovered_ids: &std::collections::BTreeSet<u32>) {
    let leaders = receipts.iter().filter(|receipt| receipt.role == ReplicaRole::Leader).count();
    assert_eq!(leaders, 1, "one leader after the restart");
    let first = &receipts[0];
    assert!([0, REQUEST_INDEX + 2].contains(&first.completed[2]), "no-quorum request at {}", first.completed[2]);
    assert!(first.completed[3] > REQUEST_INDEX + 1, "restart request at {}", first.completed[3]);
    for receipt in receipts {
        let process_id = u32::try_from(receipt.process_id).expect("process id");
        assert!(recovered_ids.contains(&process_id), "{} receipt from another process", receipt.node_id);
        assert_eq!(receipt.completed[..2], [REQUEST_INDEX, REQUEST_INDEX + 1], "{} kept the prefix", receipt.node_id);
        assert_eq!(receipt.completed[2..], first.completed[2..], "{} agrees on the suffix", receipt.node_id);
    }
}

fn five_child_invocation() -> crate::failures::Result<Option<(String, std::path::PathBuf, ChildMode)>> {
    let Some(node_id) = std::env::var_os(CHILD_NODE_ENV) else {
        return Ok(None);
    };
    let node_id = node_id
        .into_string()
        .map_err(|_| crate::failures::Failure::invalid_harness("five-voter child node ID is not UTF-8"))?;
    if !VOTERS.contains(&node_id.as_str()) {
        return Err(crate::failures::Failure::invalid_harness("five-voter child is outside static membership"));
    }
    let run_directory = std::env::var_os(CHILD_RUN_DIRECTORY_ENV)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("five-voter child is missing its run directory"))?;
    let mode = match std::env::var(CHILD_MODE_ENV).as_deref() {
        Ok("fresh") => ChildMode::Fresh,
        Ok("recover") => ChildMode::Recover,
        _ => return Err(crate::failures::Failure::invalid_harness("five-voter child mode is absent or invalid")),
    };
    Ok(Some((node_id, std::path::PathBuf::from(run_directory), mode)))
}

/// Wait for a phase file the slowest phase writes after a few transport timeouts to dead peers.
fn wait_for_phase(run_directory: &std::path::Path, name: &str) {
    let path = run_directory.join(name);
    for _attempt in 0..PHASE_POLL_LIMIT {
        if path.is_file() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(FILE_POLL_MILLISECONDS));
    }
    panic!("timed out waiting for {name}\n{}", five_diagnostics(run_directory));
}

fn wait_all(run_directory: &std::path::Path, suffix: &str) {
    for node_id in VOTERS {
        wait_for_phase(run_directory, &format!("{node_id}-{suffix}.preserves"));
    }
}

fn phase_receipt(run_directory: &std::path::Path, name: &str) -> Participant {
    wait_for_phase(run_directory, name);
    read_receipt(&run_directory.join(name)).expect("phase receipt")
}

fn five_diagnostics(run_directory: &std::path::Path) -> String {
    VOTERS
        .iter()
        .map(|node_id| {
            let log = std::fs::read_to_string(run_directory.join(format!("{node_id}-child.log")))
                .unwrap_or_else(|error| format!("log read failed: {error}"));
            format!("{node_id} child log:\n{log}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn clear_five_phase_files(run_directory: &std::path::Path) -> crate::failures::Result<()> {
    for name in [
        START_FILE,
        COMMITTED_ALL_FILE,
        MINORITY_DOWN_FILE,
        COMMITTED_MAJORITY_FILE,
        MAJORITY_DOWN_FILE,
    ] {
        remove_file_if_present(&run_directory.join(name))?;
    }
    for node_id in VOTERS {
        remove_file_if_present(&endpoint_path(run_directory, node_id))?;
        remove_file_if_present(&run_directory.join(format!("{node_id}-ready.preserves")))?;
    }
    Ok(())
}
