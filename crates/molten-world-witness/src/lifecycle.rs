//! Durable staging, publication, repeated-read and shell-port lifecycle of one witnessed head
//! transition.

pub(super) mod adapters;
pub(super) mod current;
pub(super) mod durable;
pub(super) mod effects;
pub(super) mod local;
pub(super) mod reserve;
pub(super) mod shell;

pub use adapters::LivePorts;
pub use adapters::live_clock;
pub use current::*;
pub use durable::*;
pub use local::advance_generation;
pub use shell::*;
