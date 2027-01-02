pub const MAX_REPLICA_EVIDENCE_RECORDS: usize = 1_024;
pub(super) const MAX_QUORUM_MEMBER_IDENTIFIER_BYTES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReplicaQuorumBoundary {
    Commit,
    ReadCurrentness,
}

impl ReplicaQuorumBoundary {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::ReadCurrentness => "read-currentness",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaQuorum {
    pub boundary: ReplicaQuorumBoundary,
    pub group_binding_ref: String,
    pub membership_ref: String,
    pub config_epoch: u64,
    pub term: u64,
    pub index: u64,
    pub admitted_voters: Vec<String>,
    pub acknowledgement_members: Vec<String>,
    pub source_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedReplicaQuorum {
    pub acknowledgement_members: Vec<String>,
    pub evidence_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ReplicaKind {
    GroupAdmission,
    Configuration,
    Commit,
    ReadCurrentness,
    Snapshot,
    Recovery,
    Failure,
}

impl ReplicaKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GroupAdmission => "group-admission",
            Self::Configuration => "configuration",
            Self::Commit => "commit",
            Self::ReadCurrentness => "read-currentness",
            Self::Snapshot => "snapshot",
            Self::Recovery => "recovery",
            Self::Failure => "failure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaRecord {
    pub sequence: u64,
    pub kind: ReplicaKind,
    pub term: u64,
    pub index: u64,
    pub source_ref: String,
    pub quorum_evidence_ref: Option<String>,
    pub quorum_members: Vec<String>,
    pub evidence_ref: String,
}

// r[impl molten.fabric_consistency.final_validation]
pub fn validate_replica_quorum(evidence: &ReplicaQuorum) -> crate::failures::Result<ValidatedReplicaQuorum> {
    crate::codec::validate_content_ref(&evidence.group_binding_ref)?;
    crate::codec::validate_content_ref(&evidence.membership_ref)?;
    crate::codec::validate_content_ref(&evidence.source_ref)?;
    let (admitted, acknowledgement_members) = validated_quorum_member_sets(evidence)?;
    let evidence_ref = quorum_ref(evidence, &admitted, &acknowledgement_members)?;
    Ok(ValidatedReplicaQuorum {
        acknowledgement_members,
        evidence_ref,
    })
}

pub(super) fn validated_quorum_member_sets(
    evidence: &ReplicaQuorum,
) -> crate::failures::Result<(std::collections::BTreeSet<String>, Vec<String>)> {
    if super::admitted_voter_count(evidence.admitted_voters.len()).is_none() {
        return Err(crate::failures::Failure::invalid_harness(
            "Raft quorum evidence does not bind the exact static voter count",
        ));
    }
    let admitted = unique_quorum_members(&evidence.admitted_voters, MemberCheck {
        label: "admitted voter",
        duplicate_diagnostic: "Raft quorum evidence contains duplicate admitted voters",
    })?;
    let acknowledgements = unique_quorum_members(&evidence.acknowledgement_members, MemberCheck {
        label: "acknowledgement member",
        duplicate_diagnostic: "Raft quorum evidence contains duplicate acknowledgements",
    })?;
    require_admitted_majority(&admitted, &acknowledgements)?;
    Ok((admitted, acknowledgements.into_iter().collect()))
}

pub(super) struct MemberCheck<'a> {
    pub(super) label: &'a str,
    pub(super) duplicate_diagnostic: &'a str,
}

pub(super) fn unique_quorum_members(
    members: &[String],
    check: MemberCheck<'_>,
) -> crate::failures::Result<std::collections::BTreeSet<String>> {
    for member in members {
        if member.is_empty() || member.len() > MAX_QUORUM_MEMBER_IDENTIFIER_BYTES {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "Raft quorum evidence {} is empty or exceeds its byte bound",
                check.label
            )));
        }
    }
    let unique = members.iter().cloned().collect::<std::collections::BTreeSet<_>>();
    if unique.len() != members.len() {
        return Err(crate::failures::Failure::invalid_harness(check.duplicate_diagnostic));
    }
    Ok(unique)
}

pub(super) fn require_admitted_majority(
    admitted: &std::collections::BTreeSet<String>,
    acknowledgements: &std::collections::BTreeSet<String>,
) -> crate::failures::Result<()> {
    if acknowledgements.iter().any(|member| !admitted.contains(member)) {
        return Err(crate::failures::Failure::invalid_harness(
            "Raft quorum evidence contains an acknowledgement outside admitted membership",
        ));
    }
    if acknowledgements.len() < super::majority_of(admitted.len()) {
        return Err(crate::failures::Failure::invalid_harness(
            "Raft quorum evidence lacks the required distinct admitted acknowledgements",
        ));
    }
    Ok(())
}

pub(super) fn quorum_ref(
    evidence: &ReplicaQuorum,
    admitted: &std::collections::BTreeSet<String>,
    acknowledgement_members: &[String],
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("raft-quorum-evidence-v1", vec![
        crate::codec::string(evidence.boundary.as_str()),
        crate::codec::string(&evidence.group_binding_ref),
        crate::codec::string(&evidence.membership_ref),
        crate::codec::u64_value(evidence.config_epoch),
        crate::codec::u64_value(evidence.term),
        crate::codec::u64_value(evidence.index),
        crate::codec::sequence(admitted.iter().map(crate::codec::string).collect()),
        crate::codec::sequence(acknowledgement_members.iter().map(crate::codec::string).collect()),
        crate::codec::string(&evidence.source_ref),
    ]))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaAggregateHealth {
    pub status: String,
    pub selected_record_count: usize,
    pub suppressed_heartbeat_count: u64,
    pub saturated: bool,
    pub diagnostic: Option<String>,
    pub evidence_ref: String,
    pub production_admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaLedger {
    pub(super) group_binding_ref: String,
    pub(super) service_generation: u64,
    pub(super) node_id: String,
    pub(super) record_cap: usize,
    pub(super) next_sequence: u64,
    pub(super) records: Vec<ReplicaRecord>,
    pub(super) suppressed_heartbeat_count: u64,
    pub(super) saturated: bool,
    pub(super) diagnostic: Option<String>,
    pub(super) transport_diagnostic: Option<String>,
}

pub(super) fn commit_quorum(
    state: &super::ReplicaState,
    source_ref: String,
) -> crate::failures::Result<ValidatedReplicaQuorum> {
    let acknowledgement_members: Vec<String> = state
        .membership
        .voters
        .iter()
        .filter(|voter| {
            voter.as_str() == state.node_id
                || state.match_index.get(voter.as_str()).copied().unwrap_or(super::INITIAL_COMMIT_INDEX)
                    >= state.commit_index
        })
        .cloned()
        .collect();
    debug_assert!(!acknowledgement_members.is_empty());
    debug_assert!(!state.membership.voters.is_empty());
    validate_replica_quorum(&ReplicaQuorum {
        boundary: ReplicaQuorumBoundary::Commit,
        group_binding_ref: state.profile.group_binding_ref.clone(),
        membership_ref: state.membership.membership_ref.clone(),
        config_epoch: state.membership.config_epoch,
        term: state.current_term,
        index: state.commit_index,
        admitted_voters: state.membership.voters.clone(),
        acknowledgement_members,
        source_ref,
    })
}
