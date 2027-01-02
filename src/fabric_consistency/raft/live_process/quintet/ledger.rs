//! The participant receipt a five-voter child writes at each phase: its process, role and commit
//! index, the applied index of each fixed request, and the quorum that committed the majority
//! request.

use preserves::ValueImpl as _;

use super::*;

const PARTICIPANT_SCHEMA: &str = "molten.fabric-consistency.five-voter-participant.v1";
const PARTICIPANT_FIELD_COUNT: usize = 11;
pub(super) const REQUEST_LABELS: [&str; 4] = [ALL_VOTERS_REQUEST, MAJORITY_REQUEST, NO_QUORUM_REQUEST, RESTART_REQUEST];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Participant {
    pub(super) node_id: String,
    pub(super) process_id: u64,
    pub(super) role: ReplicaRole,
    pub(super) term: u64,
    pub(super) commit_index: u64,
    /// The index each of [`REQUEST_LABELS`] was applied at; zero while it is not applied.
    pub(super) completed: [u64; 4],
    /// The log index holding the no-quorum request; zero when the log lacks it.
    pub(super) logged_no_quorum_index: u64,
    /// The acknowledgements of the commit that first covered the majority request.
    pub(super) commit_quorum_members: Vec<String>,
}

pub(super) fn caught_up_path(run_directory: &std::path::Path, node_id: &str) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-caught-up.preserves"))
}

pub(super) fn participant(node: &crate::fabric_consistency::raft::live_cluster::Node) -> Participant {
    let state = node.service.state();
    let index_of = |label: &str| {
        state
            .completed_requests
            .get(&super::super::super::tests::test_ref(label))
            .copied()
            .unwrap_or_default()
    };
    let no_quorum_ref = super::super::super::tests::test_ref(NO_QUORUM_REQUEST);
    let majority_commit = node
        .service
        .evidence()
        .records()
        .iter()
        .find(|record| record.kind == ReplicaKind::Commit && record.index > REQUEST_INDEX);
    debug_assert!(!state.node_id.is_empty());
    debug_assert!(state.commit_index >= state.last_applied);
    Participant {
        node_id: state.node_id.clone(),
        process_id: u64::from(std::process::id()),
        role: state.role,
        term: state.current_term,
        commit_index: state.commit_index,
        completed: REQUEST_LABELS.map(index_of),
        logged_no_quorum_index: state
            .log
            .iter()
            .find(|entry| entry.request_ref == no_quorum_ref)
            .map_or(0, |entry| entry.index),
        commit_quorum_members: majority_commit.map_or_else(Vec::new, |record| record.quorum_members.clone()),
    }
}

pub(super) fn participant_value(receipt: &Participant) -> preserves::IOValue {
    let mut fields = vec![
        crate::codec::string(&receipt.node_id),
        crate::codec::u64_value(receipt.process_id),
        crate::codec::string(receipt.role.as_str()),
        crate::codec::u64_value(receipt.term),
        crate::codec::u64_value(receipt.commit_index),
    ];
    fields.extend(receipt.completed.map(crate::codec::u64_value));
    fields.push(crate::codec::u64_value(receipt.logged_no_quorum_index));
    // A slice, so `iter` is the slice's own rather than `preserves::ValueImpl::iter` on `Vec`.
    let members = receipt.commit_quorum_members.as_slice();
    fields.push(crate::codec::sequence(members.iter().map(|member| crate::codec::string(member.as_str())).collect()));
    crate::codec::record(PARTICIPANT_SCHEMA, fields)
}

pub(super) fn read_receipt(path: &std::path::Path) -> crate::failures::Result<Participant> {
    let value = read_value(path)?;
    let fields = canonical::required_record(&value, PARTICIPANT_SCHEMA, PARTICIPANT_FIELD_COUNT)
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("invalid five-voter receipt: {error}")))?;
    let role = match canonical::required_string(&fields[2], "five-voter role")?.as_str() {
        "leader" => ReplicaRole::Leader,
        "follower" => ReplicaRole::Follower,
        "candidate" => ReplicaRole::Candidate,
        _ => return Err(crate::failures::Failure::invalid_harness("five-voter receipt has an invalid role")),
    };
    let mut completed = [0; 4];
    for (slot, field) in completed.iter_mut().zip(&fields[5..9]) {
        *slot = canonical::required_u64(field, "five-voter completed request")?;
    }
    let members = fields[10]
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("five-voter quorum members are not a sequence"))?;
    if members.len() > FIVE_STATIC_VOTERS {
        return Err(crate::failures::Failure::invalid_harness("five-voter quorum exceeds the static voter bound"));
    }
    debug_assert_eq!(fields.len(), PARTICIPANT_FIELD_COUNT);
    debug_assert!(members.len() <= FIVE_STATIC_VOTERS);
    Ok(Participant {
        node_id: canonical::required_string(&fields[0], "five-voter node")?,
        process_id: canonical::required_u64(&fields[1], "five-voter process")?,
        role,
        term: canonical::required_u64(&fields[3], "five-voter term")?,
        commit_index: canonical::required_u64(&fields[4], "five-voter commit")?,
        completed,
        logged_no_quorum_index: canonical::required_u64(&fields[9], "five-voter logged request")?,
        commit_quorum_members: members
            .iter()
            .map(|member| canonical::required_string(&member, "five-voter quorum member"))
            .collect::<crate::failures::Result<_>>()?,
    })
}

#[test]
fn five_voter_receipt_round_trips_and_rejects_other_schemas() {
    let receipt = Participant {
        node_id: super::super::super::tests::NODE_A.to_owned(),
        process_id: 7,
        role: ReplicaRole::Leader,
        term: 2,
        commit_index: 6,
        completed: [2, 3, 4, 6],
        logged_no_quorum_index: 4,
        commit_quorum_members: VOTERS[..3].iter().map(|voter| (*voter).to_owned()).collect(),
    };
    let workspace = crate::test_support::process_workspace("live-raft-five-receipt").expect("workspace");
    let path = workspace.to_path_buf().join("receipt.preserves");
    write_value(&path, &participant_value(&receipt)).expect("receipt write");
    assert_eq!(read_receipt(&path).expect("receipt read"), receipt);
    write_value(&path, &crate::codec::record("wrong-schema", Vec::new())).expect("wrong receipt write");
    assert!(read_receipt(&path).expect_err("wrong schema").to_string().contains("five-voter receipt"));
}
