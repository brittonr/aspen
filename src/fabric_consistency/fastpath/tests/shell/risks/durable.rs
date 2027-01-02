//! Plan risk (3): a replica acknowledges a fast acceptance only after its durable table accepted
//! the record, so a restart cannot drop an acknowledged command below the recovery threshold. The
//! restart test runs over the real Redb fast-acceptance table in a scoped storage namespace.

type Redb = crate::fabric_consistency::fastpath::shell::RedbAcceptance;
type RedbNode =
    crate::fabric_consistency::fastpath::shell::FastPathReplica<Redb, super::super::Fifo, super::super::FixedRoute>;
type Effect = crate::fabric_consistency::fastpath::shell::FastPathEffect;
type Message = crate::fabric_consistency::fastpath::shell::FastPathMessage;
type Ack = molten_fastpath_core::acceleration::accept::PositionedAcknowledgement;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Table = crate::fabric_consistency::raft::FastViewTable;

pub(in super::super) fn storage() -> (cap_tempfile::TempDir, molten_node_host::node_state::Scope) {
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary node root");
    let root = molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone root"));
    root.create_layout().expect("node state layout");
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage namespace");
    (temporary, storage)
}

/// Follower `super::super::solo::B` over the Redb table in `storage`, restored from whatever the
/// table holds.
fn redb_node(storage: &molten_node_host::node_state::Scope) -> RedbNode {
    let durability = Redb::open(storage).expect("fast-acceptance table");
    let (view, records) = durability.restore().expect("restore");
    let binding_ref = super::super::solo::group_ref();
    debug_assert!(!binding_ref.is_empty());
    debug_assert!(!super::super::solo::VOTERS.is_empty());
    crate::fabric_consistency::fastpath::shell::FastPathReplica::open(
        super::super::node_config(
            super::super::NodeBinding {
                node_id: super::super::solo::B,
                group_binding_ref: &binding_ref,
            },
            &super::super::solo::VOTERS,
        ),
        (durability, super::super::Fifo::default(), super::super::FixedRoute::fast()),
        crate::fabric_consistency::fastpath::shell::FastPathOrigin {
            view,
            records,
            observed_index: 0,
            fencing_epoch: super::super::solo::FENCING_EPOCH,
            config_epoch: super::super::solo::CONFIG_EPOCH,
        },
    )
    .expect("fast-path node")
}

/// Base term `term`, led by `super::super::solo::A`, as follower `super::super::solo::B` observes
/// it.
fn led_by_a(term: u64) -> crate::fabric_consistency::fastpath::shell::OriginView {
    crate::fabric_consistency::fastpath::shell::OriginView {
        node_id: super::super::solo::B.to_owned(),
        term,
        is_leader: false,
        leader_id: Some(super::super::solo::A.to_owned()),
        fencing_epoch: super::super::solo::FENCING_EPOCH,
        config_epoch: super::super::solo::CONFIG_EPOCH,
        is_term_committed: false,
        committed: Vec::new(),
        is_gap: false,
    }
}

fn acknowledgements(effects: &[Effect]) -> Vec<Ack> {
    effects.iter().filter_map(acknowledgement_of).collect()
}

fn acknowledgement_of(effect: &Effect) -> Option<Ack> {
    let Effect::Send(frame) = effect else {
        return None;
    };
    let Message::Acknowledge(ack) = &frame.message else {
        return None;
    };
    Some((**ack).clone())
}

fn report_of(effect: Effect) -> Option<molten_fastpath_core::acceleration::recover::RecoveryReport> {
    let Effect::Send(frame) = effect else {
        return None;
    };
    let Message::Report { report, .. } = frame.message else {
        return None;
    };
    Some(report)
}

fn operations() -> Vec<super::super::Operation> {
    (1..=3).map(|sequence| super::super::operation("session-a", sequence)).collect()
}

/// `super::super::solo::B` joins normal view one and accepts `operations` from leader
/// `super::super::solo::A`.
fn accept_in_view_one(node: &mut RedbNode, operations: &[super::super::Operation]) -> Vec<Ack> {
    let route = super::super::solo::FrameRoute {
        from: super::super::solo::A,
        to: super::super::solo::B,
    };
    node.observe_origin(&led_by_a(1)).expect("observe term one");
    node.on_frame(super::super::solo::frame(route, 1, Message::Install { view: 1 })).expect("install");
    for (operation, key) in operations.iter().zip(["k1", "k2", "k3"]) {
        let accept = Message::Accept {
            operation: Box::new(operation.clone()),
            command: super::super::put(operation, key),
        };
        node.on_frame(super::super::solo::frame(route, 1, accept)).expect("accept");
    }
    acknowledgements(&node.drain_effects())
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn acknowledgements_name_only_persisted_redb_records_and_survive_a_restart() {
    let (_root, storage) = storage();
    let mut node = redb_node(&storage);
    let operations = operations();
    let acks = accept_in_view_one(&mut node, &operations);
    let (view, records) = node.durability().restore().expect("durable records");
    assert_eq!(view, 1);
    let durable: Vec<(usize, super::super::Operation)> = records
        .iter()
        .map(|(persisted, _)| (persisted.record.position, persisted.record.operation.clone()))
        .collect();
    let acknowledged: Vec<(usize, super::super::Operation)> =
        acks.iter().map(|ack| (ack.position, ack.acknowledgement.operation.clone())).collect();
    assert_eq!(acknowledged, durable, "every acknowledgement names a record the table already holds");
    drop(node);

    let mut restarted = redb_node(&storage);
    assert_eq!(restarted.acceleration_view(), 1);
    assert_eq!(restarted.accepted(), operations, "the restart restores the durable acceptance order");
    restarted.observe_origin(&led_by_a(2)).expect("observe term two");
    let route = super::super::solo::FrameRoute {
        from: super::super::solo::A,
        to: super::super::solo::B,
    };
    restarted
        .on_frame(super::super::solo::frame(route, 2, Message::RequestReports))
        .expect("report request");
    let reported = restarted.drain_effects().into_iter().find_map(report_of);
    let report = reported.expect("the restarted replica reports to the new leader");
    assert_eq!((report.base_view, report.accepted), (2, operations));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn followers_whose_tables_refuse_the_write_acknowledge_nothing() {
    let mut trio: super::super::solo::Trio =
        super::super::solo::Trio::build(super::super::MAX_TRACKED, &[super::super::solo::B, super::super::solo::C]);
    trio.elect_and_resume(super::super::solo::A);
    let operation = super::super::operation("session-a", 1);
    trio.submit(&operation, "k1");
    for id in [super::super::solo::B, super::super::solo::C] {
        let follower = trio.node(id);
        assert_eq!(follower.counters().persist_failures, 1, "{id} could not persist");
        assert_eq!(follower.counters().acknowledged, 0, "{id} acknowledged nothing");
        assert!(follower.accepted().is_empty(), "{id} holds no undurable acceptance");
    }
    let acks = trio.effects.iter().filter(|(_, effect)| !acknowledgements(std::slice::from_ref(effect)).is_empty());
    assert_eq!(acks.count(), 0, "no acknowledgement frame was sent");
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 0);
    trio.append_proposals();
    trio.commit_all();
    assert_eq!(trio.deliveries_of(&operation).len(), 1, "the original path commits it once");
    assert_eq!(trio.deliveries_of(&operation)[0].outcome, Outcome::Committed);
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_leader_whose_table_refuses_the_write_proposes_nothing_and_answers_retryable() {
    let mut trio: super::super::solo::Trio =
        super::super::solo::Trio::build(super::super::MAX_TRACKED, &[super::super::solo::A]);
    trio.elect_and_resume(super::super::solo::A);
    let operation = super::super::operation("session-a", 1);
    trio.submit(&operation, "k1");
    assert_eq!(trio.deliveries_of(&operation)[0].outcome, Outcome::Retryable);
    let request_ref = crate::fabric_consistency::fastpath::shell::request_ref(&operation).expect("request ref");
    let is_proposed = trio
        .effects
        .iter()
        .any(|(_, effect)| matches!(effect, Effect::Propose(proposal) if proposal.request_ref == request_ref));
    assert!(!is_proposed, "an undurable acceptance is never proposed");
    assert!(trio.node(super::super::solo::A).accepted().is_empty());
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn the_table_holds_only_records_of_its_installed_view() {
    let (_root, storage) = storage();
    assert!(!Table::exists(&storage).expect("probe"), "nothing creates the table but a started shell");
    let mut table = Table::open(&storage).expect("table");
    assert!(table.append(1, b"record").is_err(), "a record of an uninstalled view is refused");
    assert!(table.load().expect("load").records.is_empty(), "and nothing was written");

    table.install(1).expect("install view one");
    let durability_ref = table.append(1, b"record").expect("durable record");
    let loaded = table.load().expect("load");
    assert_eq!((loaded.view, loaded.records.len()), (1, 1));
    assert_eq!(loaded.records[0].1, durability_ref, "the durability ref is re-derived from the stored record");
    assert!(table.append(1, b"").is_err(), "an empty record is refused");

    table.install(2).expect("install view two");
    let loaded = table.load().expect("load");
    assert_eq!((loaded.view, loaded.records.len()), (2, 0), "installing the next view clears the last one");
}
