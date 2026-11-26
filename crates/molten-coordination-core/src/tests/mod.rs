//! Kernel tests driven directly through the pure coordination functions, without a clock, Redb, or
//! Preserves encoding: sample admission, lease expiry, clock basis changes, and token installation.

mod support;
mod time;
mod tokens;
