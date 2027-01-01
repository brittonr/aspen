#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]
//! Standalone `aspen-vcs` CLI binary built on `molten-vcs-shell` + `molten-vcs-core`.

fn main() -> std::process::ExitCode {
    molten_vcs_shell::cli::run_entrypoint()
}
