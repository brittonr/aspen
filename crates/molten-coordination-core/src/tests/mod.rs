//! Kernel tests driven directly through the pure coordination functions, without a live clock,
//! Redb, or `IOValue`: sample admission, lease expiry, primitive transitions with commit-bound
//! fencing tokens, clock basis changes, token installation, and operation ids.

mod harness;
mod operations;
// Clock sample admission and basis-change tests live under `clock/`.
mod rebase;
mod replicated;
mod support;
mod time;
mod tokens;
mod transitions;
