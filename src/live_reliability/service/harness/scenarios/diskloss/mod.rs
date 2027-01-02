//! Empty starts and disk loss of reliability hosts. A host whose Raft namespace is empty at start
//! rebuilds on its own: after its disk is replaced it catches up and votes again only after its
//! floor and fence, and a cohort whose hosts all start empty still elects, even when one starts
//! first and alone. A host restored from a stale backup is detected by its leader and rebuilds
//! (`restoration`).

#![cfg(test)]

mod restoration;

use preserves::ValueImpl;

/// The host's Raft namespace under its node root: the ledger store's `coordination` directory.
const RAFT_NAMESPACE: [&str; 2] = ["ledger", "coordination"];
/// Elections fire after 2–4 s at the harness tick; this leaves a lone host several of them.
const ALONE: std::time::Duration = std::time::Duration::from_secs(8);

fn stop(cluster: &mut super::super::support::hosts::Cluster, node_id: &str) {
    let teardown = cluster.expect(cluster.client.teardown(cluster.endpoint(node_id)), "sign teardown");
    super::super::support::client::send(&teardown, cluster.endpoint(node_id));
    let exit = cluster.exit(node_id);
    assert!(exit.is_stopped(), "{node_id} stops without a latched failure: {exit:?}");
}

fn launch(cluster: &mut super::super::support::hosts::Cluster, node_id: &str) {
    let launched = cluster.launch(node_id);
    cluster.expect(launched, "host start");
}

fn wipe(cluster: &super::super::support::hosts::Cluster, node_id: &str) {
    let namespace = RAFT_NAMESPACE.iter().fold(cluster.root_path(node_id), |path, part| path.join(part));
    std::fs::remove_dir_all(namespace).expect("the stopped host's Raft namespace is removed");
}

/// The Raft durability port over the stopped host `node_id`'s own namespace.
fn raft_port(
    cluster: &super::super::support::hosts::Cluster,
    node_id: &str,
) -> crate::failures::Result<crate::fabric_consistency::raft::RedbReplicaPort> {
    let root = cluster.root(node_id)?;
    let source = crate::daemon_core::fixture_source_gate_for_tests()?;
    let authorization = super::super::super::Authorization::load(&root)?;
    let (configuration, _group) = super::super::super::Configuration::load(&authorization, &source)?;
    let profile = configuration.durability.profile.into_profile()?;
    let descriptor = configuration.durability.namespace.into_descriptor(&profile)?;
    let store = crate::local_store::DurableStoreRoot::from_ledger(
        &root.ledger_store()?,
        &crate::local_store::Locator::parse(&configuration.durability.storage_namespace)?,
    )?;
    let adapter = crate::fabric_durability::RedbDurableStateAdapter::open_root(store, profile, descriptor)?;
    debug_assert!(!configuration.replica.durable_log_ref.is_empty());
    debug_assert!(!configuration.replica.snapshot_store_ref.is_empty());
    crate::fabric_consistency::raft::RedbReplicaPort::new(
        adapter,
        crate::fabric_consistency::raft::ReplicaStorageRefs {
            durable_log_ref: configuration.replica.durable_log_ref,
            snapshot_store_ref: configuration.replica.snapshot_store_ref,
        },
    )
}

/// One durable fact of a stopped host's Raft records, in record order. Every other record (an
/// entry, a flush boundary, an intent) is `Other`, so record positions are the raw log's.
#[derive(Debug, PartialEq, Eq)]
#[octet::sealed_enum]
enum Fact {
    Marker(Option<String>),
    HardState { term: u64, has_vote: bool },
    Commit(u64),
    Other,
}

fn u64_field(value: &preserves::Value<preserves::IOValue>) -> u64 {
    value.as_u64().and_then(Result::ok).expect("an unsigned field")
}

fn fact(value: &preserves::Value<preserves::IOValue>) -> Option<Fact> {
    if let Some(fields) = value.collect_simple_record("raft-rebuild-marker-v1", Some(1)) {
        let cause = fields[0]
            .collect_simple_record("some", Some(1))
            .map(|cause| cause[0].as_string().map(std::borrow::Cow::into_owned).expect("a named rebuild cause"));
        return Some(Fact::Marker(cause));
    }
    if let Some(fields) = value.collect_simple_record("raft-hard-state-v2", Some(3)) {
        let has_vote = fields[1].collect_simple_record("none", Some(0)).is_none();
        return Some(Fact::HardState {
            term: u64_field(&fields[0]),
            has_vote,
        });
    }
    let fields = value.collect_simple_record("raft-commit-boundary-v1", Some(1))?;
    Some(Fact::Commit(u64_field(&fields[0])))
}

fn facts(cluster: &super::super::support::hosts::Cluster, node_id: &str) -> Vec<Fact> {
    let port = cluster.expect(raft_port(cluster, node_id), "stopped host's Raft port");
    port.adapter()
        .state()
        .durable_log
        .iter()
        .map(|record| {
            let decoded = crate::codec::strict_canonical_decode(&record.value).expect("canonical record");
            fact(&decoded.value).unwrap_or(Fact::Other)
        })
        .collect()
}

#[derive(Clone, Copy)]
struct RebuildTarget<'a> {
    node_id: &'a str,
    cause: &'a str,
}

/// Where `facts` (one host's whole record log since its namespace was created) cleared its rebuild
/// marker, if it did; asserts it voted on nothing before clearing it (on nothing at all without a
/// marker), set it as its very first durable record, and never moved its term or commit back.
fn rebuild_prefix(target: RebuildTarget<'_>, facts: &[Fact]) -> Option<usize> {
    let node_id = target.node_id;
    let admitted = facts.iter().position(|fact| *fact == Fact::Marker(None));
    let has_voted = facts[..admitted.unwrap_or(facts.len())]
        .iter()
        .any(|fact| matches!(fact, Fact::HardState { has_vote: true, .. }));
    assert!(!has_voted, "{node_id} voted before its admission: {facts:?}");
    assert_eq!(
        facts.first(),
        Some(&Fact::Marker(Some(target.cause.to_owned()))),
        "{node_id} rebuilds first: {facts:?}"
    );
    assert_monotone(node_id, facts);
    admitted
}

/// [`rebuild_prefix`] of a host that must have been admitted.
fn admission(target: RebuildTarget<'_>, facts: &[Fact]) -> usize {
    rebuild_prefix(target, facts).unwrap_or_else(|| panic!("{} was admitted: {facts:?}", target.node_id))
}

fn assert_monotone(node_id: &str, facts: &[Fact]) {
    let terms = facts.iter().filter_map(|fact| match fact {
        Fact::HardState { term, .. } => Some(*term),
        Fact::Marker(_) | Fact::Commit(_) | Fact::Other => None,
    });
    let commits = facts.iter().filter_map(|fact| match fact {
        Fact::Commit(index) => Some(*index),
        Fact::Marker(_) | Fact::HardState { .. } | Fact::Other => None,
    });
    assert!(terms.collect::<Vec<_>>().is_sorted(), "{node_id}'s term never regresses: {facts:?}");
    assert!(commits.collect::<Vec<_>>().is_sorted(), "{node_id}'s commit never regresses: {facts:?}");
}

fn read_through(cluster: &super::super::support::hosts::Cluster, node_id: &str) -> serde_json::Value {
    let endpoint = cluster.endpoint(node_id);
    let read = cluster.client.answered_read(endpoint, endpoint, super::super::support::hosts::CONVERGENCE);
    cluster.expect(read, "read through the host").value
}

// r[verify molten.consensus.disk_loss_rebuild]
// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_host_whose_raft_namespace_was_lost_rebuilds_on_start_and_votes_again_only_after_its_fence() {
    let mut cluster =
        super::super::support::hosts::Cluster::start("diskloss", Default::default()).expect("three reliability hosts");
    let [a, b, c] = super::super::support::cohort::NODES;
    let first =
        cluster.expect(cluster.leader_via(a, super::super::support::cohort::VALUES[0], &[b, c]), "first commit");
    let wiped = super::super::support::cohort::NODES
        .into_iter()
        .find(|node| *node != first.leader)
        .expect("a follower");
    let other = super::super::support::cohort::NODES
        .into_iter()
        .find(|node| *node != first.leader && *node != wiped)
        .expect("peer");
    stop(&mut cluster, wiped);
    let missed = cluster.client.committed_write(
        cluster.endpoint(&first.leader),
        super::super::support::cohort::VALUES[1],
        super::super::support::hosts::CONVERGENCE,
    );
    let (_write, missed_term) = cluster.expect(missed, "a commit the wiped host never saw");
    wipe(&cluster, wiped);
    // With the leader down too, no leader holds the wiped host's acknowledgements and its floor
    // cannot complete: a naive start votes for the survivor at once, a rebuilding host waits.
    stop(&mut cluster, &first.leader);
    launch(&mut cluster, wiped);
    std::thread::sleep(ALONE);
    launch(&mut cluster, &first.leader);
    let through_rebuilt = cluster.client.committed_write(
        cluster.endpoint(wiped),
        super::super::support::cohort::VALUES[0],
        super::super::support::hosts::CONVERGENCE,
    );
    cluster.expect(through_rebuilt.map(drop), "the cohort commits once every peer has reported");
    // With the leader of the moment gone, only the rebuilt host's vote can elect a leader.
    let current = cluster.expect(
        cluster.leader_via(other, super::super::support::cohort::VALUES[1], &[wiped, first.leader.as_str()]),
        "the current leader",
    );
    let survivor = if current.leader == wiped {
        other
    } else {
        stop(&mut cluster, &current.leader);
        [first.leader.as_str(), other].into_iter().find(|node| *node != current.leader).expect("a survivor")
    };
    let survivors = cluster.client.committed_write(
        cluster.endpoint(survivor),
        super::super::support::cohort::VALUES[0],
        super::super::support::hosts::CONVERGENCE,
    );
    cluster.expect(survivors.map(drop), "the rebuilt host votes again and the pair commits");
    let caught_up = serde_json::json!({"type": "integer", "value": super::super::support::cohort::VALUES[0]});
    assert_eq!(read_through(&cluster, wiped), caught_up, "the rebuilt host serves the latest commit");
    for node_id in super::super::support::cohort::NODES {
        if cluster.is_running(node_id) {
            stop(&mut cluster, node_id);
        }
    }

    let rebuilt = facts(&cluster, wiped);
    let admitted = admission(
        RebuildTarget {
            node_id: wiped,
            cause: "empty-start",
        },
        &rebuilt,
    );
    let is_fenced = rebuilt[..admitted]
        .iter()
        .any(|fact| matches!(fact, Fact::HardState { term, has_vote: false } if *term > missed_term));
    assert!(is_fenced, "a durable fence above the floor precedes admission: {rebuilt:?}");
    let has_voted_again = rebuilt[admitted..].iter().any(|fact| matches!(fact, Fact::HardState { has_vote: true, .. }));
    assert!(has_voted_again, "the admitted host votes again: {rebuilt:?}");
    for node_id in [first.leader.as_str(), other] {
        assert_monotone(node_id, &facts(&cluster, node_id));
    }
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_cohort_whose_hosts_all_start_empty_elects_even_when_one_starts_first_and_alone() {
    let mut cluster =
        super::super::support::hosts::Cluster::provisioned("fresh-cohort", Default::default()).expect("three roots");
    let [a, b, c] = super::super::support::cohort::NODES;
    launch(&mut cluster, a);
    std::thread::sleep(ALONE);
    assert!(cluster.is_running(a), "a lone empty host waits on its floor");
    launch(&mut cluster, b);
    launch(&mut cluster, c);
    cluster.expect(
        cluster.leader_via(a, super::super::support::cohort::VALUES[0], &[b, c]).map(drop),
        "the fresh cohort commits",
    );
    for node_id in super::super::support::cohort::NODES {
        stop(&mut cluster, node_id);
    }
    // A host whose floor was still open when the cohort committed may be stopped mid-rebuild;
    // every host still voted on nothing before its admission, and a quorum was admitted.
    let admitted = super::super::support::cohort::NODES
        .into_iter()
        .filter(|node_id| {
            rebuild_prefix(
                RebuildTarget {
                    node_id,
                    cause: "empty-start",
                },
                &facts(&cluster, node_id),
            )
            .is_some()
        })
        .count();
    assert!(admitted >= 2, "a quorum of the fresh cohort was admitted: {admitted}");
}
