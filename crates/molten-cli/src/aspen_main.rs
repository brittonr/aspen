#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    molten::daemon_core::install_captured_trusted_pubkeys_env(std::env::var_os(
        molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_ENV,
    ));
    molten_cli::run_aspen_entrypoint()
}
