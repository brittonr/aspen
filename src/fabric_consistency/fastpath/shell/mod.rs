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
//! Supervision (`supervision/`): a [`FastPathOverseer`] owns the service and steps it itself on
//! the replica owner's turns, restarts a failed shell after a bounded backoff from its typed
//! [`RestartLimits`], keeps the original path serving while it is down or once its restart
//! budget is spent, and drains and stops it gracefully. A failed shell never blocks base Raft.
//!
//! Time and telemetry (`telemetry/`): the service reads one injected monotonic clock, its time
//! port. Every telemetry window, latency sample, backoff, and drain deadline is a tick of it. The
//! telemetry shell measures fast and base commit latency, conflicts and fallbacks, and resource
//! use in bounded rings, feeds them to the routing port, and summarizes them into aggregate
//! evidence. Those samples describe the environment that ran the shell and support no latency or
//! benefit claim (the descriptor's `no-performance-proof` non-claim).
//!
//! Limits: one shell instance tracks at most [`MAX_TRACKED_OPERATIONS`] session operations and then
//! fails closed to the original path (no fast acceptance or attempt; the base engine alone).

// Source files are grouped by responsibility: the frame codec and wire under `framing/`, evidence,
// status, and the offline verifier under `reporting/`, supervision under `supervision/`, and the
// time port and telemetry under `telemetry/`; the module paths stay flat.
mod activation;
mod base;
mod drive;
mod framing;
mod node;
mod ports;
mod reporting;
mod service;
mod supervision;
mod telemetry;

mod runtime_facade {
    pub use super::activation::*;
    pub use super::base::*;
    pub use super::framing::codec::MAX_FAST_PATH_VIEW_OPERATIONS;
    pub use super::framing::codec::record_bytes;
    pub use super::framing::codec::record_of;
    pub use super::framing::codec::request_ref;
    pub use super::framing::wire::*;
    pub use super::node::*;
    pub use super::ports::*;
}

mod control_facade {
    pub use super::reporting::evidence::*;
    pub use super::reporting::status::*;
    pub use super::reporting::verify::*;
    pub use super::service::*;
    pub use super::supervision::policy::*;
    pub use super::supervision::supervisor::*;
    pub use super::telemetry::clock::*;
    pub use super::telemetry::*;
}

pub use self::control_facade::*;
pub use self::runtime_facade::*;
