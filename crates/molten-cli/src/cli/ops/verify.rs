//! Operator network and observability bind verification (`molten verify net`).
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]

use std::net::SocketAddr;

use molten_node_host::observability::validate_unicast_bind_addr;

#[derive(Debug, clap::Subcommand)]
pub(crate) enum VerifyCommand {
    /// Verify that a listener bind address is explicit unicast (never wildcard or port 0).
    Net(VerifyNetArgs),
}

#[derive(Debug, clap::Args)]
pub(crate) struct VerifyNetArgs {
    /// Explicit unicast `IP:PORT` listener address to validate.
    #[arg(long)]
    pub(crate) bind: SocketAddr,
    /// Emit structured JSON verification output.
    #[arg(long)]
    pub(crate) json: bool,
}

/// Result of [`verify_network_bind`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VerifyNetReport {
    pub bind: String,
    pub is_loopback: bool,
    pub is_unicast: bool,
}

/// Validate a listener bind address fail-closed against wildcard and ephemeral port 0 rules.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if `bind` is a wildcard IP or port 0.
pub fn verify_network_bind(bind: SocketAddr) -> molten::failures::Result<VerifyNetReport> {
    let validated =
        validate_unicast_bind_addr(bind).map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    Ok(VerifyNetReport {
        bind: validated.to_string(),
        is_loopback: validated.ip().is_loopback(),
        is_unicast: true,
    })
}

pub(crate) fn run(command: VerifyCommand) -> molten::failures::Result<()> {
    match command {
        VerifyCommand::Net(args) => {
            let report = verify_network_bind(args.bind)?;
            if args.json {
                let text = serde_json::to_string_pretty(&report)
                    .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
                println!("{text}");
            } else {
                println!("verify net ok bind={} loopback={}", report.bind, report.is_loopback);
            }
            Ok(())
        }
    }
}
