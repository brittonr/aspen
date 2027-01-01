//! Dispatcher and Clap introspection helpers for the primary `aspen` CLI binary.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]

#[path = "command.rs"]
mod def;

use clap::CommandFactory as _;

pub use self::def::ASPEN_TOP_LEVEL_NOUNS;

/// Return the compiled Clap [`clap::Command`] tree for the primary `aspen` binary.
#[must_use]
pub(crate) fn command() -> clap::Command {
    self::def::AspenParser::command()
}

/// Parse CLI arguments from the process environment and dispatch the `aspen` command.
pub(crate) fn run() -> molten::failures::Result<()> {
    let cli = <self::def::AspenParser as clap::Parser>::parse();
    dispatch(cli.command)
}

fn dispatch(command: Option<self::def::AspenTop>) -> molten::failures::Result<()> {
    match command {
        None => {
            println!("{}", molten::greeting());
            Ok(())
        }
        Some(self::def::AspenTop::Dev { command }) => crate::cli_dev::run(command),
        Some(self::def::AspenTop::Node { command }) => dispatch_node(command),
        Some(self::def::AspenTop::Cluster { command }) => dispatch_cluster(command),
        Some(self::def::AspenTop::Actor { command }) => molten::addressable_actor::command::run(command),
        Some(self::def::AspenTop::Dataspace { command }) => dispatch_dataspace(command),
        Some(self::def::AspenTop::World { command }) => crate::cli_world_operator::run_operator_command(command),
        Some(self::def::AspenTop::Blob { command }) => crate::cli_chunk::run(command),
        Some(self::def::AspenTop::Trace { command }) => crate::cli_trace::run(command),
        Some(self::def::AspenTop::Verify { command }) => dispatch_verify(command),
        Some(self::def::AspenTop::Policy { command }) => dispatch_policy(command),
    }
}

fn dispatch_node(command: self::def::AspenNodeCommand) -> molten::failures::Result<()> {
    match command {
        self::def::AspenNodeCommand::Init(input) => crate::cli_node::run(crate::cli_node::Command::Init(*input)),
        self::def::AspenNodeCommand::Run(input) => crate::cli_node::run(crate::cli_node::Command::Run(input)),
        self::def::AspenNodeCommand::Serve(input) => crate::cli_node::run(crate::cli_node::Command::Serve(*input)),
        self::def::AspenNodeCommand::Status(args) => crate::cli_status::run(args),
        self::def::AspenNodeCommand::Top(args) => crate::cli_top::run(args),
        self::def::AspenNodeCommand::ControlHistory(input) => {
            crate::cli_node::run(crate::cli_node::Command::ControlHistory(input))
        }
        self::def::AspenNodeCommand::Stop(input) => crate::cli_node::run(crate::cli_node::Command::Stop(input)),
        self::def::AspenNodeCommand::Show(input) => crate::cli_node::run(crate::cli_node::Command::Show(input)),
        self::def::AspenNodeCommand::SealMantleTrust(input) => {
            crate::cli_node::run(crate::cli_node::Command::SealMantleTrust(input))
        }
    }
}

fn dispatch_cluster(command: self::def::AspenClusterCommand) -> molten::failures::Result<()> {
    match command {
        self::def::AspenClusterCommand::Init(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Init(input))
        }
        self::def::AspenClusterCommand::IssueJoinToken(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::IssueJoinToken(input))
        }
        self::def::AspenClusterCommand::Join(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Join(input))
        }
        self::def::AspenClusterCommand::Start(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Start(input))
        }
        self::def::AspenClusterCommand::Status(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Status(input))
        }
        self::def::AspenClusterCommand::Stop(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Stop(input))
        }
    }
}

fn dispatch_dataspace(command: self::def::AspenDataspaceCommand) -> molten::failures::Result<()> {
    match command {
        self::def::AspenDataspaceCommand::Cell { command } => crate::cli_storage::run(command),
        self::def::AspenDataspaceCommand::VerifyDetached {
            receiver_root,
            trusted_context_ref,
        } => crate::cli_federation::run(crate::cli_federation::Command::VerifyDetached {
            receiver_root,
            trusted_context_ref,
        }),
    }
}

fn dispatch_verify(command: self::def::AspenVerifyCommand) -> molten::failures::Result<()> {
    match command {
        self::def::AspenVerifyCommand::Net(args) => crate::cli_verify::run(crate::cli_verify::VerifyCommand::Net(args)),
        self::def::AspenVerifyCommand::Attestation(args) => {
            crate::cli_source_binding::run(crate::cli_source_binding::Command::VerifyAttestation(args))
        }
        self::def::AspenVerifyCommand::EvidenceBundle {
            bundle,
            environment_declaration,
            root,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::VerifyEvidenceBundle {
            bundle,
            environment_declaration,
            root,
        }),
        self::def::AspenVerifyCommand::PolicyEvidence {
            policy,
            environment_declaration,
            bundles,
            root,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::VerifyPolicyEvidence {
            policy,
            environment_declaration,
            bundles,
            root,
        }),
        self::def::AspenVerifyCommand::ProductionPolicy {
            environment,
            policy,
            environment_declaration,
            source_binding_ref,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::VerifyProductionPolicy {
            environment,
            policy,
            environment_declaration,
            source_binding_ref,
        }),
    }
}

fn dispatch_policy(command: self::def::AspenPolicyCommand) -> molten::failures::Result<()> {
    match command {
        self::def::AspenPolicyCommand::ExportProduction {
            registration,
            environment,
            out,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::ProductionPolicyExport {
            registration,
            environment,
            out,
        }),
        self::def::AspenPolicyCommand::VerifyProduction {
            environment,
            policy,
            environment_declaration,
            source_binding_ref,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::VerifyProductionPolicy {
            environment,
            policy,
            environment_declaration,
            source_binding_ref,
        }),
        self::def::AspenPolicyCommand::VerifyEvidence {
            policy,
            environment_declaration,
            bundles,
            root,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::VerifyPolicyEvidence {
            policy,
            environment_declaration,
            bundles,
            root,
        }),
        self::def::AspenPolicyCommand::Vault { command } => crate::cli_vault::ops::run_vault_command(command),
        self::def::AspenPolicyCommand::Contract { command } => crate::cli_contract::run(command),
    }
}
