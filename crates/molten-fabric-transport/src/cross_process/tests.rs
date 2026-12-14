#[cfg(test)]
mod admission;
mod fixtures;
mod helpers;
#[cfg(test)]
#[path = "tests/direct.rs"]
mod lan;
#[cfg(test)]
mod loopback;
#[path = "parts/tests/p005/body.rs"]
mod net;

#[cfg(test)]
use preserves::ValueImpl;

#[cfg(test)]
use self::admission::*;
#[cfg(not(test))]
use self::fixtures::CLIENT_CAPABILITY_REF;
#[cfg(not(test))]
use self::fixtures::CLIENT_SECRET_BYTE;
#[cfg(not(test))]
use self::fixtures::LISTENER_CAPABILITY_REF;
#[cfg(not(test))]
use self::fixtures::LISTENER_REF;
#[cfg(not(test))]
use self::fixtures::LISTENER_SECRET_BYTE;
#[cfg(not(test))]
use self::fixtures::LOCATOR_COHORT_REF;
#[cfg(not(test))]
use self::fixtures::OBSERVED_TICK;
#[cfg(not(test))]
use self::fixtures::PEER_CONTEXT_REF;
#[cfg(not(test))]
use self::fixtures::REQUEST_REF;
#[cfg(not(test))]
use self::fixtures::SESSION_REF;
pub use self::fixtures::TEST_TIMEOUT_SECONDS;
#[cfg(not(test))]
use self::fixtures::bind_addr;
#[cfg(not(test))]
use self::fixtures::capability;
#[cfg(not(test))]
use self::fixtures::disclosure;
#[cfg(not(test))]
use self::fixtures::expected;
#[cfg(not(test))]
use self::fixtures::protocol;
#[cfg(not(test))]
use self::fixtures::test_profile;
#[cfg(not(test))]
use self::fixtures::validity;
#[cfg(test)]
use self::fixtures::*;
pub use self::helpers::CLIENT_PEER_ID;
pub use self::helpers::TEST_PEER_IDS;
pub use self::helpers::admitted_test_peer;
pub use self::helpers::admitted_test_peers;
pub use self::helpers::client_input;
pub use self::helpers::client_input_for;
pub use self::helpers::listener;
pub use self::helpers::listener_admitting;
pub use self::helpers::listener_for_peer;
pub use self::helpers::listener_with_secret;
#[cfg(test)]
use self::helpers::peer_capability;
pub use self::helpers::peer_secret;
#[cfg(test)]
use self::loopback::*;
pub use self::net::admitted_peer_with;
pub use self::net::client_input_with;
pub use self::net::derived_endpoint;
pub use self::net::listener_bound;
use super::*;
use crate::*;
