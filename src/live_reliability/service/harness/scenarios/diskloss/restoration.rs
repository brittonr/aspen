//! A host restored from a stale backup of its own Raft namespace is not empty, so it starts as a
//! voter. Its leader, which counted the acknowledgement the backup lacks, sees the host's first
//! failed append fall below that acknowledgement and sends `RebuildRequired`; the host checks the
//! claim against its own log, makes its `detected` rebuild marker durable, and votes on nothing
//! until it is admitted again.

#![cfg(test)]

/// Copy the directory tree `from` to `to`.
fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    let mut pending = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((source, target)) = pending.pop() {
        std::fs::create_dir_all(&target).expect("the copy's directory");
        for entry in std::fs::read_dir(&source).expect("a readable directory") {
            let entry = entry.expect("a directory entry");
            let copied = target.join(entry.file_name());
            if entry.file_type().expect("an entry type").is_dir() {
                pending.push((entry.path(), copied));
            } else {
                std::fs::copy(entry.path(), &copied).expect("a copied file");
            }
        }
    }
}

fn namespace(cluster: &super::super::super::support::hosts::Cluster, node_id: &str) -> std::path::PathBuf {
    super::RAFT_NAMESPACE.iter().fold(cluster.root_path(node_id), |path, part| path.join(part))
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_host_restored_from_a_stale_backup_is_detected_by_its_leader_and_rebuilds() {
    let mut cluster = super::super::super::support::hosts::Cluster::start("stale-backup", Default::default())
        .expect("three reliability hosts");
    let settled = cluster.settled(|cluster| cluster.leader_write(super::super::super::support::cohort::VALUES[0]));
    let first = cluster.expect(settled, "the full cohort elects and commits once");
    let mut followers = super::super::super::support::cohort::NODES.into_iter().filter(|node| *node != first.leader);
    let (restored, other) = (followers.next().expect("a follower"), followers.next().expect("a peer"));

    super::stop(&mut cluster, restored);
    let backup = crate::test_support::process_workspace("reliability-harness-stale-backup").expect("workspace");
    copy_tree(&namespace(&cluster, restored), &backup);
    super::launch(&mut cluster, restored);
    // With the other follower down, the commit needs the restored host's acknowledgement in the
    // leader's term: exactly what its backup lacks.
    super::stop(&mut cluster, other);
    let acknowledged = cluster.client.committed_write(
        cluster.endpoint(&first.leader),
        super::super::super::support::cohort::VALUES[1],
        super::super::super::support::hosts::CONVERGENCE,
    );
    let (_write, term) = cluster.expect(acknowledged, "a commit the restored host acknowledges");
    assert_eq!(term, first.term, "the leader keeps its term");
    super::stop(&mut cluster, restored);
    std::fs::remove_dir_all(namespace(&cluster, restored)).expect("the acknowledged namespace is removed");
    copy_tree(&backup, &namespace(&cluster, restored));
    let stale = super::facts(&cluster, restored).len();
    // The leader still leads its term and counts the acknowledgement: the restored host's first
    // failed append exposes the loss.
    super::launch(&mut cluster, other);
    super::launch(&mut cluster, restored);
    let rebuilt = cluster.settled(|cluster| cluster.leader_write(super::super::super::support::cohort::VALUES[0]));
    cluster.expect(rebuilt, "the cohort commits again once the host has rebuilt");
    let caught_up = serde_json::json!({"type": "integer", "value": super::super::super::support::cohort::VALUES[0]});
    assert_eq!(super::read_through(&cluster, restored), caught_up, "the rebuilt host serves the latest commit");
    for node_id in super::super::super::support::cohort::NODES {
        super::stop(&mut cluster, node_id);
    }

    let facts = super::facts(&cluster, restored);
    let marker = Some(super::Fact::Marker(Some("detected".to_owned())));
    let entered = facts[stale..].iter().position(|fact| Some(fact) == marker.as_ref()).map(|at| stale + at);
    let entered = entered.unwrap_or_else(|| panic!("{restored} made its detected marker durable: {facts:?}"));
    let admitted = facts[entered..].iter().position(|fact| *fact == super::Fact::Marker(None)).map(|at| entered + at);
    let admitted = admitted.unwrap_or_else(|| panic!("{restored} was admitted again: {facts:?}"));
    // Entering the rebuild keeps the durable term and the vote already cast in it; every later hard
    // state rewrites that vote. No vote in a newer term is cast before admission.
    let detected_term = facts[..entered].iter().rev().find_map(|fact| match fact {
        super::Fact::HardState { term, .. } => Some(*term),
        super::Fact::Marker(_) | super::Fact::Commit(_) | super::Fact::Other => None,
    });
    let has_voted = facts[entered..admitted]
        .iter()
        .any(|fact| matches!(fact, super::Fact::HardState { term, has_vote: true } if Some(*term) > detected_term));
    assert!(!has_voted, "{restored} voted in no newer term between detection and admission: {facts:?}");
    super::assert_monotone(restored, &facts[stale..]);
}
