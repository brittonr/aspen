use super::*;

// The pre-vote round's two records (Raft dissertation §9.6), in the same `raft-message-envelope-v1`
// envelope, sender check and peer authentication as every other Raft message. A member built
// before pre-vote decodes neither record and refuses the envelope, so a mixed cohort fails closed:
// the older member never answers a pre-vote, and the newer one never starts an election on it.

pub(super) const PRE_VOTE_ARITY: usize = 7;
pub(super) const PRE_VOTE_RESPONSE_ARITY: usize = 6;
pub(super) const TIMEOUT_NOW_ARITY: usize = 4;

// r[impl molten.consensus.raft_pre_vote]
pub(super) fn pre_vote_message_value(message: &Message) -> crate::failures::Result<preserves::IOValue> {
    if let Message::PreVote {
        term,
        candidate_id,
        round_ref,
        last_log_index,
        last_log_term,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("pre-vote", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(candidate_id),
            crate::codec::string(round_ref),
            crate::codec::u64_value(*last_log_index),
            crate::codec::u64_value(*last_log_term),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::PreVoteResponse {
        term,
        voter_id,
        round_ref,
        granted,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("pre-vote-response", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(voter_id),
            crate::codec::string(round_ref),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(*granted)),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::TimeoutNow {
        term,
        leader_id,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("timeout-now", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(leader_id),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else {
        Err(crate::failures::Failure::invalid_harness("pre-vote encoding admitted a non-pre-vote message"))
    }
}

// r[impl molten.consensus.raft_pre_vote]
pub(super) fn parse_pre_vote_message(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Option<Message>> {
    let parsed = if let Some(fields) = value.collect_simple_record("pre-vote", Some(PRE_VOTE_ARITY)) {
        Some(Message::PreVote {
            term: required_u64(&fields[0], "Raft pre-vote term")?,
            candidate_id: required_string(&fields[1], "Raft pre-vote candidate id")?,
            round_ref: required_string(&fields[2], "Raft pre-vote round ref")?,
            last_log_index: required_u64(&fields[3], "Raft pre-vote last log index")?,
            last_log_term: required_u64(&fields[4], "Raft pre-vote last log term")?,
            config_epoch: required_u64(&fields[5], "Raft pre-vote config epoch")?,
            fencing_epoch: required_u64(&fields[6], "Raft pre-vote fencing epoch")?,
        })
    } else if let Some(fields) = value.collect_simple_record("pre-vote-response", Some(PRE_VOTE_RESPONSE_ARITY)) {
        Some(Message::PreVoteResponse {
            term: required_u64(&fields[0], "Raft pre-vote response term")?,
            voter_id: required_string(&fields[1], "Raft pre-vote voter id")?,
            round_ref: required_string(&fields[2], "Raft pre-vote response round ref")?,
            granted: required_bool(&fields[3], "Raft pre-vote decision")?,
            config_epoch: required_u64(&fields[4], "Raft pre-vote response config epoch")?,
            fencing_epoch: required_u64(&fields[5], "Raft pre-vote response fencing epoch")?,
        })
    } else if let Some(fields) = value.collect_simple_record("timeout-now", Some(TIMEOUT_NOW_ARITY)) {
        Some(Message::TimeoutNow {
            term: required_u64(&fields[0], "Raft timeout-now term")?,
            leader_id: required_string(&fields[1], "Raft timeout-now leader id")?,
            config_epoch: required_u64(&fields[2], "Raft timeout-now config epoch")?,
            fencing_epoch: required_u64(&fields[3], "Raft timeout-now fencing epoch")?,
        })
    } else {
        None
    };
    debug_assert!(parsed.is_none() || value.is_record());
    debug_assert!(PRE_VOTE_ARITY > 0);
    Ok(parsed)
}
