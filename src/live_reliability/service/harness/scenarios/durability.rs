//! The recipe's durable mechanism admits the live Raft port's buffered log append; only the
//! machine-loss `FlushLog` makes an append durable, and acknowledgement still follows that flush.

#![cfg(test)]

use crate::fabric_consistency::raft::ReplicaDurabilityEffects as _;

const BUFFERED: &str = "buffered";
const MACHINE_LOSS: &str = "machine-loss";
const UNSUPPORTED: &str = "UnsupportedDurability";
/// One log mutation record and one flush record.
const FLUSHED_RECORDS: usize = 2;

#[test]
fn a_recipe_store_admits_the_buffered_raft_append_and_makes_it_durable_only_at_the_flush() {
    let durability = recipe_store();
    let workspace = crate::test_support::process_workspace("reliability-harness-durable-levels").expect("workspace");

    let mut unflushed = port(&workspace, &durability, &[BUFFERED, MACHINE_LOSS]).expect("recipe store");
    unflushed.persist_entries(None, &[entry()]).expect("the recipe admits the buffered append");
    assert_eq!(unflushed.adapter().state().buffered_log.len(), 1);
    assert!(unflushed.adapter().state().durable_log.is_empty(), "a buffered append is not yet durable");
    drop(unflushed);
    let reopened = port(&workspace, &durability, &[BUFFERED, MACHINE_LOSS]).expect("reopened store");
    assert!(
        reopened.adapter().state().durable_log.is_empty(),
        "an unflushed append does not survive the process"
    );
    drop(reopened);

    let mut flushed = port(&workspace, &durability, &[BUFFERED, MACHINE_LOSS]).expect("recipe store");
    flushed.persist_entries(None, &[entry()]).expect("buffered append");
    flushed.flush_log(1).expect("machine-loss flush");
    drop(flushed);
    let reopened = port(&workspace, &durability, &[BUFFERED, MACHINE_LOSS]).expect("reopened store");
    assert_eq!(reopened.adapter().state().durable_log.len(), FLUSHED_RECORDS);
}

#[test]
fn a_store_missing_either_level_denies_the_append_or_the_flush_the_raft_port_needs() {
    let durability = recipe_store();
    // The previous recipe declaration: every Raft log append is denied, quarantining the host.
    let workspace = crate::test_support::process_workspace("reliability-harness-machine-loss-only").expect("workspace");
    let mut machine_loss_only = port(&workspace, &durability, &[MACHINE_LOSS]).expect("store");
    let denied = machine_loss_only.persist_entries(None, &[entry()]).expect_err("buffered append denied");
    assert!(denied.to_string().contains(UNSUPPORTED), "{denied}");

    // Without machine-loss, nothing can be flushed, so nothing could be acknowledged.
    let workspace = crate::test_support::process_workspace("reliability-harness-buffered-only").expect("workspace");
    let mut buffered_only = port(&workspace, &durability, &[BUFFERED]).expect("store");
    buffered_only.persist_entries(None, &[entry()]).expect("buffered append");
    let denied = buffered_only.flush_log(1).expect_err("machine-loss flush denied");
    assert!(denied.to_string().contains(UNSUPPORTED), "{denied}");
    assert!(buffered_only.adapter().state().durable_log.is_empty());
}

// r[verify molten.consensus.reliability_replay_and_failstop]
#[test]
fn recipe_configured_hosts_commit_through_every_host_and_recover_their_logs_without_quarantine() {
    let mut cluster =
        super::super::support::hosts::Cluster::start("durable", Default::default()).expect("three reliability hosts");
    let [a, b, c] = super::super::support::cohort::NODES;
    cluster.expect(cluster.leader_via(a, super::super::support::cohort::VALUES[0], &[b, c]).map(drop), "first commit");
    for (node_id, value) in super::super::support::cohort::NODES
        .into_iter()
        .zip(super::super::support::cohort::VALUES.into_iter().cycle())
    {
        let commit =
            cluster
                .client
                .committed_write(cluster.endpoint(node_id), value, super::super::support::hosts::CONVERGENCE);
        cluster.expect(commit.map(drop), "write through every host");
    }
    for node_id in super::super::support::cohort::NODES {
        let read = cluster.client.answered_read(
            cluster.endpoint(node_id),
            cluster.endpoint(node_id),
            super::super::support::hosts::CONVERGENCE,
        );
        let value = cluster.expect(read, "read through every host").value;
        assert_eq!(value, serde_json::json!({"type": "integer", "value": super::super::support::cohort::VALUES[0]}));
        assert!(cluster.is_running(node_id), "{node_id} never quarantined");
    }

    // Every host stops cleanly, then recovers from its own durable log and commits again.
    for node_id in super::super::support::cohort::NODES {
        let teardown = cluster.expect(cluster.client.teardown(cluster.endpoint(node_id)), "sign teardown");
        super::super::support::client::send(&teardown, cluster.endpoint(node_id));
        let exit = cluster.exit(node_id);
        assert!(exit.is_stopped(), "{node_id} stops without a latched failure: {exit:?}");
        let relaunched = cluster.launch(node_id);
        cluster.expect(relaunched, "recovery restart");
    }
    let commit = cluster.client.committed_write(
        cluster.endpoint(a),
        super::super::support::cohort::VALUES[1],
        super::super::support::hosts::CONVERGENCE,
    );
    cluster.expect(commit.map(drop), "commit after every host recovered");
}

/// The durable store declaration the recipe signs into every node's configuration.
fn recipe_store() -> super::super::super::Durability {
    let material = super::super::support::cohort::materialize(Default::default()).expect("recipe cohort");
    let configuration: super::super::super::Configuration =
        serde_json::from_value(material.nodes[0].grant.configuration.clone()).expect("signed configuration");
    configuration.durability
}

/// A Raft durable port over the recipe's store, declaring `levels` with re-derived identities.
fn port(
    root: &std::path::Path,
    durability: &super::super::super::Durability,
    levels: &[&str],
) -> crate::failures::Result<crate::fabric_consistency::raft::RedbReplicaPort> {
    let mut definition = serde_json::to_value(&durability.profile)
        .map_err(|error| super::super::support::cohort::invalid(error.to_string()))?;
    definition["supported_levels"] = serde_json::json!(levels);
    if let Some(fields) = definition.as_object_mut() {
        fields.remove("profile_ref");
    }
    let profile: super::super::super::profiles::DurableStateProfileDto =
        serde_json::from_value(super::super::super::profiles::referenced(definition)?)
            .map_err(|error| super::super::support::cohort::invalid(error.to_string()))?;
    let mut namespace = durability.namespace.clone();
    namespace.profile_ref.clone_from(&profile.profile_ref);
    namespace.atomicity_domain.supported_levels = levels.iter().map(|level| (*level).to_string()).collect();
    let profile = profile.into_profile()?;
    let namespace = namespace.into_descriptor(&profile)?;
    let adapter = crate::fabric_durability::RedbDurableStateAdapter::open(root, profile, namespace)?;
    debug_assert!(!levels.is_empty());
    debug_assert_eq!(adapter.state().buffered_log.len(), 0);
    crate::fabric_consistency::raft::RedbReplicaPort::new(
        adapter,
        crate::fabric_consistency::raft::ReplicaStorageRefs {
            durable_log_ref: super::super::support::cohort::reference("durable-log"),
            snapshot_store_ref: super::super::support::cohort::reference("snapshot-store"),
        },
    )
}

fn entry() -> crate::fabric_consistency::raft::ReplicatedEntry {
    crate::fabric_consistency::raft::ReplicatedEntry {
        index: 1,
        term: 1,
        request_ref: super::super::support::cohort::reference("request"),
        command_ref: super::super::support::cohort::reference("command"),
        command_schema_ref: super::super::support::cohort::reference("command-schema"),
    }
}
