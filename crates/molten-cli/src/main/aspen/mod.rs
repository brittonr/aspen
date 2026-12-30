//! Dispatcher and Clap introspection helpers for the primary `aspen` CLI binary.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]

mod command;

use clap::CommandFactory as _;

pub use self::command::ASPEN_TOP_LEVEL_NOUNS;

/// Return the compiled Clap [`clap::Command`] tree for the primary `aspen` binary.
#[must_use]
pub(crate) fn command() -> clap::Command {
    self::command::AspenCli::command()
}

/// Parse CLI arguments from the process environment and dispatch the `aspen` command.
pub(crate) fn run() -> molten::failures::Result<()> {
    let cli = <self::command::AspenCli as clap::Parser>::parse();
    dispatch(cli.command)
}

fn dispatch(command: Option<self::command::AspenTop>) -> molten::failures::Result<()> {
    match command {
        None => {
            println!("{}", molten::greeting());
            Ok(())
        }
        Some(self::command::AspenTop::Dev { command }) => crate::cli_dev::run(command),
        Some(self::command::AspenTop::Node { command }) => dispatch_node(command),
        Some(self::command::AspenTop::Cluster { command }) => dispatch_cluster(command),
        Some(self::command::AspenTop::Actor { command }) => molten::addressable_actor::command::run(command),
        Some(self::command::AspenTop::Dataspace { command }) => dispatch_dataspace(command),
        Some(self::command::AspenTop::World { command }) => crate::cli_world_operator::run_world_command(command),
        Some(self::command::AspenTop::Blob { command }) => crate::cli_chunk::run(command),
        Some(self::command::AspenTop::Trace { command }) => crate::cli_trace::run(command),
        Some(self::command::AspenTop::Verify { command }) => dispatch_verify(command),
        Some(self::command::AspenTop::Policy { command }) => dispatch_policy(command),
    }
}

fn dispatch_node(command: self::command::AspenNodeCommand) -> molten::failures::Result<()> {
    match command {
        self::command::AspenNodeCommand::Init(input) => crate::cli_node::run(crate::cli_node::Command::Init(*input)),
        self::command::AspenNodeCommand::Run(input) => crate::cli_node::run(crate::cli_node::Command::Run(input)),
        self::command::AspenNodeCommand::Serve(input) => crate::cli_node::run(crate::cli_node::Command::Serve(*input)),
        self::command::AspenNodeCommand::Status(args) => crate::cli_status::run(args),
        self::command::AspenNodeCommand::Top(args) => crate::cli_top::run(args),
        self::command::AspenNodeCommand::ControlHistory(input) => {
            crate::cli_node::run(crate::cli_node::Command::ControlHistory(input))
        }
        self::command::AspenNodeCommand::Stop(input) => crate::cli_node::run(crate::cli_node::Command::Stop(input)),
        self::command::AspenNodeCommand::Show(input) => crate::cli_node::run(crate::cli_node::Command::Show(input)),
        self::command::AspenNodeCommand::SealMantleTrust(input) => {
            crate::cli_node::run(crate::cli_node::Command::SealMantleTrust(input))
        }
    }
}

fn dispatch_cluster(command: self::command::AspenClusterCommand) -> molten::failures::Result<()> {
    match command {
        self::command::AspenClusterCommand::Init(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Init(input))
        }
        self::command::AspenClusterCommand::IssueJoinToken(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::IssueJoinToken(input))
        }
        self::command::AspenClusterCommand::Join(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Join(input))
        }
        self::command::AspenClusterCommand::Start(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Start(input))
        }
        self::command::AspenClusterCommand::Status(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Status(input))
        }
        self::command::AspenClusterCommand::Stop(input) => {
            crate::cli_cluster::ops::run(crate::cli_cluster::ops::args::Command::Stop(input))
        }
    }
}

fn dispatch_dataspace(command: self::command::AspenDataspaceCommand) -> molten::failures::Result<()> {
    match command {
        self::command::AspenDataspaceCommand::Cell { command } => crate::cli_storage::run(command),
        self::command::AspenDataspaceCommand::VerifyDetached {
            receiver_root,
            trusted_context_ref,
        } => crate::cli_federation::run(crate::cli_federation::Command::VerifyDetached {
            receiver_root,
            trusted_context_ref,
        }),
    }
}

fn dispatch_verify(command: self::command::AspenVerifyCommand) -> molten::failures::Result<()> {
    match command {
        self::command::AspenVerifyCommand::Net(args) => {
            crate::cli_verify::run(crate::cli_verify::VerifyCommand::Net(args))
        }
        self::command::AspenVerifyCommand::Attestation(args) => {
            crate::cli_source_binding::run(crate::cli_source_binding::Command::VerifyAttestation(args))
        }
        self::command::AspenVerifyCommand::EvidenceBundle {
            bundle,
            environment_declaration,
            root,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::VerifyEvidenceBundle {
            bundle,
            environment_declaration,
            root,
        }),
        self::command::AspenVerifyCommand::PolicyEvidence {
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
        self::command::AspenVerifyCommand::ProductionPolicy {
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

fn dispatch_policy(command: self::command::AspenPolicyCommand) -> molten::failures::Result<()> {
    match command {
        self::command::AspenPolicyCommand::ExportProduction {
            registration,
            environment,
            out,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::ProductionPolicyExport {
            registration,
            environment,
            out,
        }),
        self::command::AspenPolicyCommand::VerifyProduction {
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
        self::command::AspenPolicyCommand::VerifyEvidence {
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
        self::command::AspenPolicyCommand::Vault { command } => crate::cli_vault::ops::run_vault_command(command),
        self::command::AspenPolicyCommand::Contract { command } => crate::cli_contract::run(command),
    }
}
