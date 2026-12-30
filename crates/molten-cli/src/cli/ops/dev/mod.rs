//! Progressive local developer workflow commands (`dev up`, `dev down`, `dev deploy`, `dev build`).
//!
//! Strictly isolated onto `DevTrustAnchor` (`aspen.trust.dev-ephemeral.v1`), separate ephemeral
//! state roots and keyrings, and explicit loopback-only listeners. Never invokes production
//! `node run` source admission or emits production startup receipts.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]

pub(crate) mod args;
#[path = "build.rs"]
pub(crate) mod compile;
pub(crate) mod lifecycle;
#[path = "deploy.rs"]
pub(crate) mod push;
pub(crate) mod receipts;

pub(crate) fn run(command: args::DevCommand) -> molten::failures::Result<()> {
    match command {
        args::DevCommand::Up(input) => lifecycle::run_up(*input),
        args::DevCommand::Down(input) => lifecycle::run_down(input),
        args::DevCommand::Deploy(input) => push::run_deploy(*input),
        args::DevCommand::Build(input) => compile::run_build(*input),
    }
}
