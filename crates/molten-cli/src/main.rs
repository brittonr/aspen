#![feature(register_tool)]
#![register_tool(octet)]
fn capture_trusted_pubkeys_env() -> Option<std::ffi::OsString> {
    let matches = clap::Command::new("molten-env-capture")
        .no_binary_name(true)
        .arg(
            clap::Arg::new("trusted-pubkeys-env")
                .env(molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_ENV)
                .value_parser(clap::value_parser!(std::ffi::OsString)),
        )
        .try_get_matches_from(std::iter::empty::<&str>())
        .ok()?;
    matches.get_one::<std::ffi::OsString>("trusted-pubkeys-env").cloned()
}

fn main() -> std::process::ExitCode {
    molten::daemon_core::install_captured_trusted_pubkeys_env(capture_trusted_pubkeys_env());
    molten_cli::run_entrypoint()
}
