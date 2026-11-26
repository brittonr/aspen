//! The explicit inputs of one sans-I/O protocol transition.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub protocol_id: String,
    pub phase: String,
    pub state_ref: String,
    pub sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub event_kind: String,
    pub message_ref: String,
    pub freshness_ref: String,
    pub sequence: u64,
    pub requires_authority: bool,
    pub requires_policy: bool,
    pub requires_replay: bool,
    pub malformed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub limit_profile_ref: String,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub replay_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_response_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub state: State,
    pub event: Event,
    pub facts: Facts,
}
