#![cfg(test)]

use preserves::ValueImpl as _;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Observation {
    pub(super) node_id: String,
    pub(super) process_id: u64,
    pub(super) endpoint_identity: String,
    pub(super) role: ReplicaRole,
    pub(super) term: u64,
    pub(super) commit_index: u64,
    pub(super) last_applied: u64,
    pub(super) quorum_term: u64,
    pub(super) pending_read_count: u64,
    pub(super) snapshot_ref: String,
    pub(super) request_completed: bool,
    pub(super) quorum_loss_request_uncommitted: bool,
    pub(super) application_applied: bool,
    pub(super) application_restored: bool,
    pub(super) durable_record_count: u64,
    pub(super) durable_snapshot_count: u64,
    pub(super) clean_shutdown: bool,
    pub(super) recovery_ref: String,
    pub(super) group_binding_ref: String,
    pub(super) membership_ref: String,
    pub(super) config_epoch: u64,
    pub(super) admitted_voters: Vec<String>,
    pub(super) commit_effect_ref: String,
    pub(super) commit_quorum_ref: String,
    pub(super) commit_quorum_members: Vec<String>,
}

pub(super) fn path(run_directory: &std::path::Path, node_id: &str) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-terminal.preserves"))
}

pub(super) fn checkpoint_path(run_directory: &std::path::Path, node_id: &str) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-checkpoint.preserves"))
}

pub(super) fn read_checkpoint_receipts(run_directory: &std::path::Path) -> [Observation; HARNESS_VOTERS] {
    [
        read(&checkpoint_path(run_directory, super::super::tests::NODE_A)).expect("node A checkpoint"),
        read(&checkpoint_path(run_directory, super::super::tests::NODE_B)).expect("node B checkpoint"),
        read(&checkpoint_path(run_directory, super::super::tests::NODE_C)).expect("node C checkpoint"),
    ]
}

pub(super) fn read_terminal_receipts(run_directory: &std::path::Path) -> [Observation; HARNESS_VOTERS] {
    [
        read(&path(run_directory, super::super::tests::NODE_A)).expect("node A terminal receipt"),
        read(&path(run_directory, super::super::tests::NODE_B)).expect("node B terminal receipt"),
        read(&path(run_directory, super::super::tests::NODE_C)).expect("node C terminal receipt"),
    ]
}

fn read(path: &std::path::Path) -> crate::failures::Result<Observation> {
    parse(&read_value(path)?)
}

pub(super) fn parse(value: &preserves::IOValue) -> crate::failures::Result<Observation> {
    let fields = canonical::required_record(value, RECEIPT_SCHEMA, RECEIPT_FIELD_COUNT)
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("invalid participant receipt: {error}")))?;
    let observation = Observation {
        node_id: canonical::required_string(&fields[0], "receipt node")?,
        process_id: canonical::required_u64(&fields[1], "receipt process")?,
        endpoint_identity: canonical::required_string(&fields[2], "receipt endpoint")?,
        role: parse_role(&fields[3])?,
        term: canonical::required_u64(&fields[4], "receipt term")?,
        commit_index: canonical::required_u64(&fields[5], "receipt commit")?,
        last_applied: canonical::required_u64(&fields[6], "receipt applied")?,
        quorum_term: canonical::required_u64(&fields[7], "receipt quorum term")?,
        pending_read_count: canonical::required_u64(&fields[8], "receipt pending reads")?,
        snapshot_ref: canonical::required_string(&fields[9], "receipt snapshot")?,
        request_completed: canonical::required_bool(&fields[10], "receipt completed request")?,
        quorum_loss_request_uncommitted: canonical::required_bool(&fields[11], "receipt quorum-loss request")?,
        application_applied: canonical::required_bool(&fields[12], "receipt application apply")?,
        application_restored: canonical::required_bool(&fields[13], "receipt application restore")?,
        durable_record_count: canonical::required_u64(&fields[14], "receipt durable records")?,
        durable_snapshot_count: canonical::required_u64(&fields[15], "receipt durable snapshots")?,
        clean_shutdown: canonical::required_bool(&fields[16], "receipt clean shutdown")?,
        recovery_ref: canonical::required_string(&fields[17], "receipt recovery ref")?,
        group_binding_ref: canonical::required_string(&fields[18], "receipt group binding")?,
        membership_ref: canonical::required_string(&fields[19], "receipt membership")?,
        config_epoch: canonical::required_u64(&fields[20], "receipt configuration epoch")?,
        admitted_voters: parse_member_sequence(&fields[21], "receipt admitted voters")?,
        commit_effect_ref: canonical::required_string(&fields[22], "receipt commit effect")?,
        commit_quorum_ref: canonical::required_string(&fields[23], "receipt commit quorum")?,
        commit_quorum_members: parse_member_sequence(&fields[24], "receipt commit quorum members")?,
    };
    debug_assert_eq!(fields.len(), RECEIPT_FIELD_COUNT);
    debug_assert!(observation.admitted_voters.len() <= HARNESS_VOTERS);
    Ok(observation)
}

fn parse_member_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<Vec<std::string::String>> {
    let members = value
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected sequence for {label}")))?;
    if members.len() > HARNESS_VOTERS {
        return Err(crate::failures::Failure::invalid_harness(format!("{label} exceeds the static voter bound")));
    }
    members.iter().map(|member| canonical::required_string(&member, label)).collect()
}

fn parse_role(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<ReplicaRole> {
    match canonical::required_string(value, "receipt role")?.as_str() {
        "leader" => Ok(ReplicaRole::Leader),
        "follower" => Ok(ReplicaRole::Follower),
        _ => Err(crate::failures::Failure::invalid_harness("participant receipt has an invalid role")),
    }
}

pub(super) struct EndpointId(pub(super) String);
pub(super) struct EndpointIdRef<'a>(pub(super) &'a str);

pub(super) fn from_node(
    node_id: &str,
    endpoint_identity: EndpointIdRef<'_>,
    node: &crate::fabric_consistency::raft::live_cluster::Node,
) -> crate::failures::Result<Observation> {
    let state = node.service.state();
    let application = node.service.ports().application.handler();
    let durability = node.service.ports().durability.adapter().state();
    // The commit that first covered the fixed request; the leader's no-op may have committed alone
    // first.
    let commit_evidence = node
        .service
        .evidence()
        .records()
        .iter()
        .find(|record| record.kind == ReplicaKind::Commit && record.index >= REQUEST_INDEX);
    let commit_effect_ref = commit_evidence.map_or_else(String::new, |record| record.source_ref.clone());
    let commit_quorum_ref = commit_evidence.and_then(|record| record.quorum_evidence_ref.clone()).unwrap_or_default();
    let commit_quorum_members = commit_evidence.map_or_else(Vec::new, |record| record.quorum_members.clone());
    debug_assert!(!node_id.is_empty());
    debug_assert!(state.commit_index >= state.last_applied);
    Ok(Observation {
        node_id: node_id.to_string(),
        process_id: u64::from(std::process::id()),
        endpoint_identity: endpoint_identity.0.to_string(),
        role: state.role,
        term: state.current_term,
        commit_index: state.commit_index,
        last_applied: state.last_applied,
        quorum_term: state.quorum_confirmed_term.unwrap_or(INITIAL_TERM),
        pending_read_count: u64::try_from(state.pending_reads.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("pending read count overflow"))?,
        snapshot_ref: state.snapshot.as_ref().map_or_else(String::new, |snapshot| snapshot.snapshot_ref.clone()),
        request_completed: state.completed_requests.contains_key(&super::super::tests::test_ref(REQUEST_LABEL)),
        quorum_loss_request_uncommitted: !state
            .completed_requests
            .contains_key(&super::super::tests::test_ref(QUORUM_LOSS_REQUEST_LABEL)),
        application_applied: application.applied_request_refs.contains(&super::super::tests::test_ref(REQUEST_LABEL)),
        application_restored: application.restored_application_state_ref
            == Some(super::super::tests::test_ref(APPLICATION_STATE_LABEL)),
        durable_record_count: u64::try_from(durability.durable_log.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("durable record count overflow"))?,
        durable_snapshot_count: u64::try_from(durability.snapshots.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("durable snapshot count overflow"))?,
        clean_shutdown: false,
        recovery_ref: node.recovery_ref.clone().unwrap_or_default(),
        group_binding_ref: state.profile.group_binding_ref.clone(),
        membership_ref: state.membership.membership_ref.clone(),
        config_epoch: state.membership.config_epoch,
        admitted_voters: state.membership.voters.clone(),
        commit_effect_ref,
        commit_quorum_ref,
        commit_quorum_members,
    })
}

pub(super) fn value(receipt: &Observation) -> preserves::IOValue {
    crate::codec::record(RECEIPT_SCHEMA, vec![
        crate::codec::string(&receipt.node_id),
        crate::codec::u64_value(receipt.process_id),
        crate::codec::string(&receipt.endpoint_identity),
        crate::codec::string(match receipt.role {
            ReplicaRole::Leader => "leader",
            ReplicaRole::Follower | ReplicaRole::Candidate => "follower",
        }),
        crate::codec::u64_value(receipt.term),
        crate::codec::u64_value(receipt.commit_index),
        crate::codec::u64_value(receipt.last_applied),
        crate::codec::u64_value(receipt.quorum_term),
        crate::codec::u64_value(receipt.pending_read_count),
        crate::codec::string(&receipt.snapshot_ref),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(receipt.request_completed)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(receipt.quorum_loss_request_uncommitted)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(receipt.application_applied)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(receipt.application_restored)),
        crate::codec::u64_value(receipt.durable_record_count),
        crate::codec::u64_value(receipt.durable_snapshot_count),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(receipt.clean_shutdown)),
        crate::codec::string(&receipt.recovery_ref),
        crate::codec::string(&receipt.group_binding_ref),
        crate::codec::string(&receipt.membership_ref),
        crate::codec::u64_value(receipt.config_epoch),
        member_sequence_value(&receipt.admitted_voters),
        crate::codec::string(&receipt.commit_effect_ref),
        crate::codec::string(&receipt.commit_quorum_ref),
        member_sequence_value(&receipt.commit_quorum_members),
    ])
}

fn member_sequence_value(members: &[std::string::String]) -> preserves::IOValue {
    let values = members.iter().map(|member| crate::codec::string(member.as_str())).collect();
    crate::codec::sequence(values)
}

pub(super) fn assert_active_receipts(receipts: &[Observation; HARNESS_VOTERS]) {
    assert_distinct_identity(receipts);
    assert!(receipts.iter().all(|receipt| !receipt.clean_shutdown));
    assert!(receipts.iter().all(|receipt| receipt.recovery_ref.is_empty()));
    let leader = &receipts[0];
    assert_eq!(leader.role, ReplicaRole::Leader);
    assert_eq!(leader.commit_index, REQUEST_INDEX);
    assert_eq!(leader.last_applied, REQUEST_INDEX);
    assert_eq!(leader.quorum_term, leader.term);
    assert_eq!(leader.pending_read_count, 1);
    assert!(leader.request_completed);
    assert!(leader.quorum_loss_request_uncommitted);
    assert!(leader.application_applied);
    assert!(leader.durable_record_count > 0);
    let quorum_ref = validate_commit_quorum(leader).expect("offline process commit quorum evidence");
    assert_eq!(quorum_ref, leader.commit_quorum_ref);
    assert_eq!(receipts[1].commit_index, REQUEST_INDEX);
    assert!(receipts[1].application_applied);
    assert_eq!(receipts[2].commit_index, REQUEST_INDEX);
    assert!(receipts[2].application_restored);
    assert_eq!(receipts[2].durable_snapshot_count, 1);
}

pub(super) fn assert_recovery_receipts(receipts: &[Observation; HARNESS_VOTERS]) {
    assert_distinct_identity(receipts);
    for receipt in receipts {
        assert!(receipt.clean_shutdown);
        assert!(receipt.term > STALE_LEADER_TERM);
        assert_eq!(receipt.term, receipts[1].term);
        // The re-elected leader's own no-op may or may not have committed when the stop arrives.
        assert!(receipt.commit_index >= REQUEST_INDEX);
        assert_eq!(receipt.last_applied, receipt.commit_index);
        assert_eq!(receipt.pending_read_count, 0);
        assert!(receipt.request_completed);
        assert!(receipt.quorum_loss_request_uncommitted);
        crate::codec::validate_content_ref(&receipt.recovery_ref).expect("recovery receipt ref");
    }
    assert_eq!(receipts[0].role, ReplicaRole::Follower);
    assert_eq!(receipts[1].role, ReplicaRole::Leader);
    assert_eq!(receipts[1].quorum_term, receipts[1].term);
    assert_eq!(receipts[2].role, ReplicaRole::Follower);
    assert!(receipts[0].application_restored);
    assert!(receipts[1].application_applied);
    assert!(receipts[2].application_restored);
    assert_eq!(receipts[0].durable_snapshot_count, 1);
    assert_eq!(receipts[2].durable_snapshot_count, 1);
}

pub(super) fn validate_commit_quorum(receipt: &Observation) -> crate::failures::Result<String> {
    let validated = validate_replica_quorum(&ReplicaQuorum {
        boundary: ReplicaQuorumBoundary::Commit,
        group_binding_ref: receipt.group_binding_ref.clone(),
        membership_ref: receipt.membership_ref.clone(),
        config_epoch: receipt.config_epoch,
        term: receipt.term,
        index: receipt.commit_index,
        admitted_voters: receipt.admitted_voters.clone(),
        acknowledgement_members: receipt.commit_quorum_members.clone(),
        source_ref: receipt.commit_effect_ref.clone(),
    })?;
    if validated.evidence_ref != receipt.commit_quorum_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "distinct-process commit quorum evidence binding mismatch",
        ));
    }
    Ok(validated.evidence_ref)
}

fn assert_distinct_identity(receipts: &[Observation; HARNESS_VOTERS]) {
    let process_ids = receipts.iter().map(|receipt| receipt.process_id).collect::<std::collections::BTreeSet<_>>();
    let endpoint_ids =
        receipts.iter().map(|receipt| &receipt.endpoint_identity).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(process_ids.len(), HARNESS_VOTERS);
    assert_eq!(endpoint_ids.len(), HARNESS_VOTERS);
}
