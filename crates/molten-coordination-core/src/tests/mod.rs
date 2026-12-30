//! Kernel tests driven directly through the pure coordination functions, without a live clock,
//! Redb, or `IOValue`: sample admission, lease expiry, primitive transitions with commit-bound
//! fencing tokens, clock basis changes, token installation, and operation ids.

mod harness;
mod operations;
// Clock sample admission and basis-change tests live under `clock/`.
#[path = "clock/rebase.rs"]
mod rebase;
mod replicated;
mod support;
#[path = "clock/time.rs"]
mod time;
#[path = "clock/tokens.rs"]
mod tokens;
mod transitions;
