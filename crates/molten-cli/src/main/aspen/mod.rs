//! Dispatcher and Clap introspection helpers for the primary `aspen` CLI binary.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]

mod command;

use clap::CommandFactory as _;
use clap::Parser as _;

pub use self::command::ASPEN_TOP_LEVEL_NOUNS;
use self::command::AspenCli;
use self::command::AspenClusterCommand;
use self::command::AspenDataspaceCommand;
use self::command::AspenNodeCommand;
use self::command::AspenPolicyCommand;
use self::command::AspenTop;
use self::command::AspenVerifyCommand;

/// Return the compiled Clap [`clap::Command`] tree for the primary `aspen` binary.
#[must_use]
pub(crate) fn command() -> clap::Command {
    AspenCli::command()
}

/// Parse CLI arguments from the process environment and dispatch the `aspen` command.
pub(crate) fn run() -> molten::failures::Result<()> {
    let cli = AspenCli::parse();
    dispatch(cli.command)
}

fn dispatch(command: Option<AspenTop>) -> molten::failures::Result<()> {
    match command {
        None => {
            println!("{}", molten::greeting());
            Ok(())
        }
        Some(AspenTop::Dev { command }) => crate::cli_dev::run(command),
        Some(AspenTop::Node { command }) => dispatch_node(command),
        Some(AspenTop::Cluster { command }) => dispatch_cluster(command),
        Some(AspenTop::Actor { command }) => molten::addressable_actor::command::run(command),
        Some(AspenTop::Dataspace { command }) => dispatch_dataspace(command),
        Some(AspenTop::World { command }) => crate::cli_world_operator::run_world_command(command),
        Some(AspenTop::Blob { command }) => crate::cli_chunk::run(command),
        Some(AspenTop::Trace { command }) => crate::cli_trace::run(command),
        Some(AspenTop::Verify { command }) => dispatch_verify(command),
        Some(AspenTop::Policy { command }) => dispatch_policy(command),
    }
}

fn dispatch_node(command: AspenNodeCommand) -> molten::failures::Result<()> {
    match command {
        AspenNodeCommand::Init(input) => crate::cli_node::run(crate::cli_node::Command::Init(*input)),
        AspenNodeCommand::Run(input) => crate::cli_node::run(crate::cli_node::Command::Run(input)),
        AspenNodeCommand::Serve(input) => crate::cli_node::run(crate::cli_node::Command::Serve(*input)),
        AspenNodeCommand::Status(args) => crate::cli_status::run(args),
        AspenNodeCommand::Top(args) => crate::cli_top::run(args),
        AspenNodeCommand::ControlHistory(input) => {
            crate::cli_node::run(crate::cli_node::Command::ControlHistory(input))
        }
        AspenNodeCommand::Stop(input) => crate::cli_node::run(crate::cli_node::Command::Stop(input)),
        AspenNodeCommand::Show(input) => crate::cli_node::run(crate::cli_node::Command::Show(input)),
        AspenNodeCommand::SealMantleTrust(input) => {
            crate::cli_node::run(crate::cli_node::Command::SealMantleTrust(input))
        }
    }
}

fn dispatch_cluster(command: AspenClusterCommand) -> molten::failures::Result<()> {
    match command {
        AspenClusterCommand::Init(input) => crate::cli_cluster::run(crate::cli_cluster::Command::Init(input)),
        AspenClusterCommand::IssueJoinToken(input) => {
            crate::cli_cluster::run(crate::cli_cluster::Command::IssueJoinToken(input))
        }
        AspenClusterCommand::Join(input) => crate::cli_cluster::run(crate::cli_cluster::Command::Join(input)),
        AspenClusterCommand::Start(input) => crate::cli_cluster::run(crate::cli_cluster::Command::Start(input)),
        AspenClusterCommand::Status(input) => crate::cli_cluster::run(crate::cli_cluster::Command::Status(input)),
        AspenClusterCommand::Stop(input) => crate::cli_cluster::run(crate::cli_cluster::Command::Stop(input)),
    }
}

fn dispatch_dataspace(command: AspenDataspaceCommand) -> molten::failures::Result<()> {
    match command {
        AspenDataspaceCommand::Cell { command } => crate::cli_storage::run(command),
        AspenDataspaceCommand::VerifyDetached {
            receiver_root,
            trusted_context_ref,
        } => crate::cli_federation::run(crate::cli_federation::Command::VerifyDetached {
            receiver_root,
            trusted_context_ref,
        }),
    }
}

fn dispatch_verify(command: AspenVerifyCommand) -> molten::failures::Result<()> {
    match command {
        AspenVerifyCommand::Net(args) => crate::cli_verify::run(crate::cli_verify::VerifyCommand::Net(args)),
        AspenVerifyCommand::Attestation(args) => {
            crate::cli_source_binding::run(crate::cli_source_binding::Command::VerifyAttestation(args))
        }
        AspenVerifyCommand::EvidenceBundle {
            bundle,
            environment_declaration,
            root,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::VerifyEvidenceBundle {
            bundle,
            environment_declaration,
            root,
        }),
        AspenVerifyCommand::PolicyEvidence {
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
        AspenVerifyCommand::ProductionPolicy {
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

fn dispatch_policy(command: AspenPolicyCommand) -> molten::failures::Result<()> {
    match command {
        AspenPolicyCommand::ExportProduction {
            registration,
            environment,
            out,
        } => crate::cli_reliability::run(crate::cli_reliability::Command::ProductionPolicyExport {
            registration,
            environment,
            out,
        }),
        AspenPolicyCommand::VerifyProduction {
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
        AspenPolicyCommand::VerifyEvidence {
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
        AspenPolicyCommand::Vault { command } => crate::cli_vault::run_vault_command(command),
        AspenPolicyCommand::Contract { command } => crate::cli_contract::run(command),
    }
}
