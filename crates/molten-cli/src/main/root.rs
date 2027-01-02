#[path = "root/command.rs"]
mod command;

#[cfg(test)]
pub(crate) type RuntimeCommand = command::Runtime;
#[cfg(test)]
pub(crate) type TestCommand = command::Test;
#[cfg(test)]
pub(crate) type TopCommand = command::Top;

#[cfg(test)]
pub(crate) fn try_parse_args<I, T>(args: I) -> Result<Option<TopCommand>, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    <command::RootParser as clap::Parser>::try_parse_from(args).map(|cli| cli.command)
}

#[derive(Debug, Clone, clap::Args)]
pub(crate) struct RetentionEvidenceArgs {
    #[arg(long = "retention-requester")]
    pub(crate) requester_ref: Option<String>,
    #[arg(long = "retention-policy-ref")]
    pub(crate) policy_refs: Vec<String>,
    #[arg(long = "retention-authority-ref")]
    pub(crate) authority_refs: Vec<String>,
    #[arg(long = "retention-evidence-ref")]
    pub(crate) evidence_refs: Vec<String>,
    #[arg(long = "retention-retained-ref")]
    pub(crate) retained_refs: Vec<String>,
    #[arg(long = "retention-remote-peer-ref")]
    pub(crate) remote_peer_refs: Vec<String>,
    #[arg(long = "retention-remote-ref")]
    pub(crate) remote_refs: Vec<String>,
    #[arg(long = "retention-reference-index-ref")]
    pub(crate) reference_index_refs: Vec<String>,
    #[arg(long = "retention-remote-gc-ref")]
    pub(crate) remote_gc_refs: Vec<String>,
    #[arg(long = "retention-remote-clearance-ref")]
    pub(crate) remote_clearance_refs: Vec<String>,
    #[arg(long = "retention-reference-index-complete")]
    pub(crate) is_reference_index_complete: bool,
}

impl RetentionEvidenceArgs {
    pub(crate) fn into_retention_evidence(self) -> molten::custody::DestructiveEvidence {
        molten::custody::DestructiveEvidence {
            requester_ref: self.requester_ref,
            policy_refs: self.policy_refs,
            authority_refs: self.authority_refs,
            evidence_refs: self.evidence_refs,
            retained_refs: self.retained_refs,
            remote_peer_refs: self.remote_peer_refs,
            remote_refs: self.remote_refs,
            reference_index_refs: self.reference_index_refs,
            remote_gc_refs: self.remote_gc_refs,
            remote_clearance_refs: self.remote_clearance_refs,
            is_reference_index_complete: self.is_reference_index_complete,
        }
    }
}
pub(crate) fn command() -> clap::Command {
    <command::RootParser as clap::CommandFactory>::command()
}

pub(crate) fn run() -> molten::failures::Result<()> {
    let cli = <command::RootParser as clap::Parser>::parse();
    match cli.command {
        None => {
            println!("{}", molten::greeting());
            Ok(())
        }
        Some(command::Top::Dev { command }) => crate::cli_dev::run(command),
        Some(command::Top::Dashboard(args)) => crate::cli_top::run(args),
        Some(command::Top::Status(args)) => crate::cli_status::run(args),
        Some(command::Top::Trace { command }) => crate::cli_trace::run(command),
        Some(command::Top::Verify { command }) => crate::cli_verify::run(command),
        Some(command::Top::Compute { command }) => crate::cli_compute::run(command),
        Some(command::Top::Cluster { command }) => crate::cli_cluster::ops::run(command),
        Some(command::Top::Test { command }) => run_test_command(command),
        Some(command::Top::Dogfood { command }) => crate::cli_dogfood::run_dogfood_command(command),
        Some(command::Top::Receipts { command }) => crate::cli_receipts::run_receipts_command(command),
        Some(command::Top::Evidence { command }) => match command {
            command::Evidence::Qualify {
                source_root,
                scenario,
                out,
            } => crate::cli_qualification::run(crate::cli_qualification::RunInput {
                source_root,
                scenario,
                out,
            }),
            command::Evidence::QualifyPeer { role, run_directory } => {
                crate::cli_qualification::run_peer(role, run_directory)
            }
        },
        Some(command::Top::Node { command }) => crate::cli_node::run(command),
        Some(command::Top::AddressableActor { command }) => molten::addressable_actor::command::run(command),
        Some(command::Top::Reliability { command }) => crate::cli_reliability::run(command),
        Some(command::Top::SourceBinding { command }) => crate::cli_source_binding::run(command),
        Some(command::Top::Federation { command }) => crate::cli_federation::run(command),
        #[cfg(feature = "spacewasm-pilot")]
        Some(command::Top::Spacewasm { command }) => crate::cli_pilots::spacewasm::run(command),
        Some(command::Top::Peer { command }) => crate::cli_peer::run(command),
        Some(command::Top::Runtime { command }) => run_runtime_command(command),
        Some(command::Top::FabricTime { command }) => crate::cli_fabric_time::run_command(command),
        Some(command::Top::FabricSimulation { command }) => crate::cli_fabric_simulation::run_command(command),
        Some(command::Top::SystemExtension { command }) => crate::cli_system_extension::run_command(command),
        Some(command::Top::Vault { command }) => crate::cli_vault::ops::run_vault_command(command),
        Some(command::Top::World { command }) => crate::cli_world_operator::run_operator_command(command),
        Some(command::Top::WorldCommit { command }) => crate::cli_world_commit::run_world_commit_command(command),
        Some(command::Top::WorldSnapshot { command }) => crate::cli_world_snapshot::run_world_snapshot_command(command),
        Some(command::Top::WorldAuthority { command }) => {
            crate::cli_world_authority::run_world_authority_command(command)
        }
        Some(command::Top::WorldHead { command }) => crate::cli_world_head::run_world_head_command(command),
        Some(command::Top::WorldDistribution { command }) => {
            crate::cli_world_distribution::run_world_distribution_command(command)
        }
        Some(command::Top::WorldMerge { command }) => crate::cli_world_merge::run_world_merge_command(command),
        Some(command::Top::WorldPromotion { command }) => {
            crate::cli_world_promotion::run_world_promotion_command(command)
        }
        Some(command::Top::RisingTide { command }) => crate::cli_rising_tide::run_rising_tide_command(command),
        Some(command::Top::MantleCoord { command }) => crate::cli_mantle_coord::run_mantle_coord_command(command),
        Some(command::Top::Contract { command }) => crate::cli_contract::run(command),
    }
}

pub(crate) fn run_runtime_command(command: command::Runtime) -> molten::failures::Result<()> {
    match command {
        command::Runtime::Config { config } => {
            let source = std::fs::read_to_string(&config).map_err(molten::failures::Failure::from)?;
            let startup = molten::engine::RuntimeStartupConfig::from_nickel_export_json(&source)?;
            println!(
                "runtime config ok source=nickel actors={} subscriptions={}",
                startup.actors.len(),
                startup.subscriptions.len()
            );
            Ok(())
        }
    }
}

pub(crate) fn run_test_command(command: command::Test) -> molten::failures::Result<()> {
    match command {
        #[cfg(feature = "chaoscontrol-conformance")]
        command::Test::Chaoscontrol { command } => crate::cli_chaoscontrol::run(command),
        command::Test::Run { suite, report_out } => crate::cli_harness::run_harness_suite_command(suite, report_out),
        command::Test::Replay { report, failure_out } => {
            crate::cli_harness::run_harness_replay_command(report, failure_out)
        }
        command::Test::ReplayFixture { command } => crate::cli_replay_fixture::run_replay_fixture_command(command),
        command::Test::Report { command } => crate::cli_report::run_report_command(command),
        command::Test::Gate { command } => crate::cli_gate::run_gate_command(command),
        command::Test::Drift { command } => crate::cli_drift::run_command(command),
        command::Test::Gateway { command } => crate::cli_gateway::run_command(command),
        command::Test::Receipt { command } => crate::cli_receipts::run_receipt_command(command),
        command::Test::Ledger { command } => crate::cli_ledger::run_ledger_command(command),
        command::Test::Chain { command } => crate::cli_ledger::run_chain_command(command),
        command::Test::Chunk { command } => crate::cli_chunk::run(command),
        command::Test::Storage { command } => crate::cli_storage::run(command),
        command::Test::Artifact { command } => crate::cli_artifact::run(command),
        command::Test::Schema { command } => crate::cli_schema::run(command),
        command::Test::Cache { command } => crate::cli_cache::run(command),
        command::Test::Upgrade { command } => crate::cli_upgrade::run_upgrade_command(command),
        command::Test::Transcript { command } => crate::cli_transcript::run(command),
        command::Test::Rewrite { command } => crate::cli_rewrite::run_rewrite_command(command),
        command::Test::Catalog { command } => crate::cli_catalog::run(command),
        command::Test::Job { command } => crate::cli_job::run_job_command(command),
        command::Test::Remote { command } => crate::cli_remote::run_remote_command(command),
        command::Test::Delivery { command } => crate::cli_delivery::run_delivery_command(command),
        command::Test::Retention { command } => crate::cli_retention::run_retention_command(command),
        command::Test::Provenance { command } => crate::cli_provenance::run_provenance_command(command),
        command::Test::Protocol { command } => crate::cli_protocol::run_protocol_command(command),
        command::Test::Raft { command } => crate::cli_raft::run_raft_command(command),
        command::Test::Plugin { command } => crate::cli_plugin::run_plugin_command(command),
        command::Test::Coordination { command } => crate::cli_coordination::run_coordination_command(command),
        command::Test::Secrets { command } => crate::cli_secrets::run_secrets_command(command),
        command::Test::Service { command } => crate::cli_service::run_service_command(command),
        command::Test::Vat { command } => crate::cli_vat::run_vat_command(command),
        command::Test::NixosVm { command } => crate::cli_nixos_vm::run_nixos_vm_command(command),
        command::Test::Traceability { command } => crate::cli_traceability::def::run_traceability_command(command),
        command::Test::ProdSoak { command } => crate::cli_prod_soak::run_prod_soak_command(command),
        command::Test::Octet { command } => crate::cli_octet::run_octet_command(command),
        command::Test::Node { command } => crate::cli_node::run(command),
        command::Test::Repro { command } => crate::cli_repro::run_repro_command(command),
    }
}
