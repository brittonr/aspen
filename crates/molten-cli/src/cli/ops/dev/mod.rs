//! Progressive local developer workflow commands (`dev up`, `dev down`, `dev deploy`, `dev build`).
//!
//! Strictly isolated onto `DevTrustAnchor` (`aspen.trust.dev-ephemeral.v1`), separate ephemeral
//! state roots and keyrings, and explicit loopback-only listeners. Never invokes production
//! `node run` source admission or emits production startup receipts.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]

mod args;
mod build;
mod deploy;
mod lifecycle;
mod receipts;

pub(crate) use self::args::DevCommand;
#[cfg(test)]
pub(crate) use self::args::DevDeploy;
#[cfg(test)]
pub(crate) use self::args::DevDown;
#[cfg(test)]
pub(crate) use self::args::DevUp;
#[cfg(test)]
pub(crate) use self::build::inspect_mantle_bundle;
#[cfg(test)]
pub(crate) use self::deploy::deploy_bundle_to_dev_cluster;
#[cfg(test)]
pub(crate) use self::lifecycle::dev_down_cluster;
#[cfg(test)]
pub(crate) use self::lifecycle::dev_up_cluster;
pub(crate) use self::receipts::DEV_DEPLOY_RECEIPT_SCHEMA;
pub(crate) use self::receipts::DEV_MANTLE_BUILD_RECEIPT_SCHEMA;
#[cfg(test)]
pub(crate) use self::receipts::DEV_SESSION_TOKEN_REL;
pub(crate) use self::receipts::DEV_SHUTDOWN_RECEIPT_SCHEMA;
#[cfg(test)]
pub(crate) use self::receipts::DEV_STARTUP_RECEIPT_FILE;
pub(crate) use self::receipts::DevBuildReceipt;
pub(crate) use self::receipts::DevClusterStartupReceipt;
pub(crate) use self::receipts::DevDeployReceipt;
pub(crate) use self::receipts::DevShutdownReceipt;
#[cfg(test)]
pub(crate) use self::receipts::reconstruct_dev_anchor;

pub(crate) fn run(command: DevCommand) -> molten::failures::Result<()> {
    match command {
        DevCommand::Up(input) => lifecycle::run_up(*input),
        DevCommand::Down(input) => lifecycle::run_down(input),
        DevCommand::Deploy(input) => deploy::run_deploy(*input),
        DevCommand::Build(input) => build::run_build(*input),
    }
}
