#![forbid(unsafe_code)]
//! Standalone minimal-TCB `aspen-vault` server and operator CLI binary.
//!
//! Built directly from `molten-vault-shell` + `molten-vault-core` with zero dependency on the root
//! `molten` crate, Wasmtime, Steel, or Nickel.

fn main() -> std::process::ExitCode {
    molten_vault_shell::cli::run_entrypoint()
}
