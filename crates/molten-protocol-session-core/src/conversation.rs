//! Protocol sessions over canonical packed values.
//!
//! A protocol manifest installs through the [`crate::choreography::Projector`] port into one
//! endpoint per role ([`admit`]); a session state then advances only along its projected actions
//! by sending, receiving, choosing, or offering ([`steps`]); and a lifecycle gate replays the
//! install and every operation receipt to decide whether the evidence is consistent ([`audit`]).
//! [`typed`] binds the same transitions to the typed-facade receipts and payload access. Every
//! receipt is a canonical `PackedValue` whose identity is BLAKE3 over its canonical bytes.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod admit;
pub mod audit;
pub mod kinds;
pub mod steps;
pub mod typed;
pub mod wire;

mod errors {
    mod actions {
        pub const PROTOCOL_TRANSITION_UNSUPPORTED_OPERATION: &str = "unsupported protocol endpoint operation";
        pub const PROTOCOL_TRANSITION_SEND_EXPECTED: &str = "endpoint does not expect send";
        pub const PROTOCOL_TRANSITION_RECEIVE_EXPECTED: &str = "endpoint does not expect receive";
        pub const PROTOCOL_TRANSITION_BRANCH_EXPECTED: &str = "endpoint does not expect internal choice";
        pub const PROTOCOL_TRANSITION_OFFER_EXPECTED: &str = "endpoint does not expect offer";
        pub const PROTOCOL_TRANSITION_SEND_MISMATCH: &str = "send does not match projected action";
        pub const PROTOCOL_TRANSITION_RECEIVE_MISMATCH: &str = "message does not match projected receive action";
    }

    mod states {
        pub const PROTOCOL_TRANSITION_BRANCH_MISSING: &str = "branch label is not offered by projected state";
        pub const PROTOCOL_TRANSITION_OFFER_MISSING: &str = "offer label is not projected";
        pub const PROTOCOL_TRANSITION_MESSAGE_MISSING: &str = "protocol receive transition requires message evidence";
        pub const PROTOCOL_TRANSITION_NEXT_BINDING: &str = "protocol transition next state binding mismatch";
        pub const PROTOCOL_TRANSITION_NEXT_SEQUENCE: &str = "protocol transition next sequence is not prior+1";
        pub const PROTOCOL_TRANSITION_NEXT_STATE: &str = "protocol transition next local state mismatch";
        pub const PROTOCOL_TRANSITION_SEEN_MESSAGES: &str = "protocol transition seen message refs mismatch";
    }

    pub use self::actions::*;
    pub use self::states::*;
}

pub use admit::*;
pub use audit::*;
pub use errors::*;
pub use kinds::*;
pub use steps::*;
pub use typed::*;
