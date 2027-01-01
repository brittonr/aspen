use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmissionSighting {
    NotSubmitted,
    PossiblySubmitted,
    DurablySubmitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseSighting {
    NotExpected,
    Received,
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurableReadBackStatus {
    Prior,
    Applied,
    Missing,
    Corrupt,
    Contradictory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableReadBack {
    pub status: DurableReadBackStatus,
    pub state_ref: Option<String>,
    pub record_ref: Option<String>,
    pub observed_generation: Option<u64>,
    pub independent_witness: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosOperationSighting {
    pub case_id: String,
    pub operation_id: String,
    pub phase: FaultPhase,
    pub submission: SubmissionSighting,
    pub response: ResponseSighting,
    pub read_back: DurableReadBack,
    pub owner_decision: RecoveryClass,
    pub whole_store_rollback: bool,
    pub cleanup_authorized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConcurrentOutcome {
    Applied,
    AlreadyComplete,
    Stale,
    Superseded,
    Conflict,
    Uncertain,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConcurrentOperationSighting {
    pub operation_id: String,
    pub mutation: ChaosTamperKind,
    pub expected_generation: u64,
    pub pre_state_ref: String,
    pub outcome: ConcurrentOutcome,
    pub effect_release_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedSubscriberSighting {
    pub case_id: String,
    pub phase: FaultPhase,
    pub checkpoint_before: crate::committed_stream::JournalCursor,
    pub checkpoint_after_restart: crate::committed_stream::JournalCursor,
    pub published: Vec<crate::committed_stream::SealedChangeEvent>,
    pub delivered_before_restart: Vec<crate::committed_stream::SealedChangeEvent>,
    pub delivered_after_restart: Vec<crate::committed_stream::SealedChangeEvent>,
    pub deduplicated: Vec<crate::committed_stream::SealedChangeEvent>,
    pub restart_count: u32,
}
