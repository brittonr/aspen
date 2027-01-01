//! The sans-I/O protocol core: a protocol state, one incoming event, and explicit authority,
//! policy, replay, and resource facts decide the next transition without performing effects.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod decide;
pub mod effects;
pub mod model;
pub mod screen;

mod constants {
    pub const DECISION_PASS: &str = "pass";
    pub const DECISION_DENY: &str = "deny";
    pub const PHASE_INIT: &str = "init";
    pub const PHASE_ACTIVE: &str = "active";
    pub const PHASE_CLOSED: &str = "closed";
    pub const EVENT_OPEN: &str = "open";
    pub const EVENT_MESSAGE: &str = "message";
    pub const EVENT_CLOSE: &str = "close";
    /// A transition emits at most this many outbound envelopes or effect intents.
    pub const MAX_OUTPUTS: usize = 128;
    /// A transition or shell drain reports at most this many diagnostics.
    pub const MAX_DIAGNOSTICS: usize = 512;
    /// An event may advance the protocol sequence by at most this much.
    pub const MAX_SEQUENCE_ADVANCE: u64 = 1;
}

pub use constants::*;
pub use decide::evaluate_transition;
pub use effects::drain_shell_outputs_after_gates;
pub use effects::replay_fixture_value;
