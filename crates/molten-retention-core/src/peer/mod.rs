//! Remote GC clearances and the request, response, import, and live workflow that carry them.
//!
//! A remote clearance records a peer's statement that a remote copy of an object is no longer
//! retained, so a destructive action may proceed. The requester builds a clearance request, the
//! peer answers it with a response that embeds the request and the clearance it issued, and the
//! requester imports the response: the import re-checks the binding of response to request, peer,
//! and remote, and keeps the clearance only when every check passes. The live workflow records
//! the same exchange over a transport, whose receipts stay opaque references here.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod answer;
pub mod ask;
pub mod embed;
pub mod intake;
pub mod relay;
pub mod slip;
