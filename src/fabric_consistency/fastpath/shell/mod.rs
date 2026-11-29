//! The live shell of the default-off consensus fast path, beside one base Raft replica.
//!
//! The acceleration view is the Raft term and the term's leader is the one active proposer. Each
//! replica keeps a durable acceptance log in its own Redb fast-acceptance table and acknowledges a
//! command only after the record is durable. The leader feeds the base engine `Propose` in exactly
//! its acceptance order, collects acknowledgements on the fast path's own Iroh ALPN, commits fast
//! when the stable-view decision allows, and otherwise leaves the operation to the original path;
//! both paths converge through one session-keyed ledger. A new term pauses every replica, and the
//! new leader holds client work until the ordered recovery and its marker commit.
//!
//! Nothing here runs unless composite admission admitted the acceleration under the experimental
//! loopback harness selection, which exists only under `test-fixtures` (operator decision D1).
//! Every other decision leaves no fast-path table, no fast-path frame, and the base replica's
//! evidence exactly as it is without the shell. No status, evidence, or decision here admits
//! production or claims a benefit.
//!
//! Limits: one shell instance tracks at most [`MAX_TRACKED_OPERATIONS`] session operations and then
//! fails closed to the original path (no fast acceptance or attempt; the base engine alone). The
//! shell measures no latency: aggregate health windows carry zero latency samples, so nothing here
//! supports a latency or benefit claim (the descriptor's `no-performance-proof` non-claim).

#![allow(
    tigerstyle::non_trait_imports,
    tigerstyle::path_segment_repetition,
    reason = "fast-path wire and base-replica names stay explicit at the shell boundary"
)]

// Source files are grouped by responsibility: the frame codec and wire under `framing/`, evidence,
// status, and the offline verifier under `reporting/`; the module paths stay flat.
mod activation;
mod base;
#[path = "framing/codec.rs"]
mod codec;
mod drive;
#[path = "reporting/evidence.rs"]
mod evidence;
mod node;
mod ports;
mod service;
#[path = "reporting/status.rs"]
mod status;
#[path = "reporting/verify.rs"]
mod verify;
#[path = "framing/wire.rs"]
mod wire;

pub use activation::*;
pub use base::*;
pub use codec::MAX_FAST_PATH_VIEW_OPERATIONS;
pub use codec::record_bytes;
pub use codec::record_of;
pub use codec::request_ref;
pub use evidence::*;
pub use node::*;
pub use ports::*;
pub use service::*;
pub use status::*;
pub use verify::*;
pub use wire::*;
