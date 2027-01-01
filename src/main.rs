//! Retained legacy path for external source-scope gates (`nix/checks/core.nix`, `crates/molten-octet/src/gate/core/scope.rs`).
//! The `molten` binary entrypoint and CLI shell now live in `crates/molten-cli/src/main.rs`.

#![feature(register_tool)]
#![register_tool(octet)]
fn main() {}
