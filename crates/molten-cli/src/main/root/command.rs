#[derive(Debug, clap::Parser)]
#[command(name = "molten", version, about = "Aspen distributed runtime (development preview)")]
pub(super) struct Cli {
    #[command(subcommand)]
    pub(super) command: Option<Top>,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Top {
    /// Progressive local developer commands (`dev up`, `dev down`, `dev deploy`, `dev build`).
    Dev {
        #[command(subcommand)]
        command: crate::cli_dev::args::DevCommand,
    },
    /// Strictly read-only cluster, Raft, workload, and vault observability view.
    #[command(name = "top")]
    Dashboard(crate::cli_top::TopArgs),
    /// Strictly read-only node state-root status via `NodeStateView` (zero writes).
    Status(crate::cli_status::StatusArgs),
    /// Flight-recorder capsule capture and offline empty-root time-travel debugger.
    Trace {
        #[command(subcommand)]
        command: crate::cli_trace::TraceCommand,
    },
    /// Network and observability configuration verifiers (`verify net`).
    Verify {
        #[command(subcommand)]
        command: crate::cli_verify::VerifyCommand,
    },
    /// Live hardware compute offers, reservations, and strictly read-only capacity dashboard.
    Compute {
        #[command(subcommand)]
        command: crate::cli_compute::input::ComputeCommand,
    },
    Cluster {
        #[command(subcommand)]
        command: crate::cli_cluster::ops::args::Command,
    },
    Test {
        #[command(subcommand)]
        command: Test,
    },
    Dogfood {
        #[command(subcommand)]
        command: crate::cli_dogfood::DogfoodCommand,
    },
    Receipts {
        #[command(subcommand)]
        command: crate::cli_receipts::ReceiptsCommand,
    },
    Evidence {
        #[command(subcommand)]
        command: Evidence,
    },
    Node {
        #[command(subcommand)]
        command: crate::cli_node::Command,
    },
    AddressableActor {
        #[command(subcommand)]
        command: molten::addressable_actor::command::Subcommand,
    },
    Reliability {
        #[command(subcommand)]
        command: crate::cli_reliability::Command,
    },
    SourceBinding {
        #[command(subcommand)]
        command: crate::cli_source_binding::Command,
    },
    Federation {
        #[command(subcommand)]
        command: crate::cli_federation::Command,
    },
    #[cfg(feature = "spacewasm-pilot")]
    Spacewasm {
        #[command(subcommand)]
        command: crate::cli_pilots::spacewasm::Command,
    },
    Peer {
        #[command(subcommand)]
        command: crate::cli_peer::Command,
    },
    Runtime {
        #[command(subcommand)]
        command: Runtime,
    },
    FabricTime {
        #[command(subcommand)]
        command: crate::cli_fabric_time::command::ClockAction,
    },
    FabricSimulation {
        #[command(subcommand)]
        command: crate::cli_fabric_simulation::command::ScenarioAction,
    },
    SystemExtension {
        #[command(subcommand)]
        command: crate::cli_system_extension::Command,
    },
    Vault {
        #[command(subcommand)]
        command: crate::cli_vault::def::VaultCommand,
    },
    World {
        #[command(subcommand)]
        command: crate::cli_world_operator::WorldCommand,
    },
    WorldCommit {
        #[command(subcommand)]
        command: crate::cli_world_commit::WorldCommitCommand,
    },
    WorldSnapshot {
        #[command(subcommand)]
        command: crate::cli_world_snapshot::WorldSnapshotCommand,
    },
    WorldAuthority {
        #[command(subcommand)]
        command: crate::cli_world_authority::WorldAuthorityCommand,
    },
    WorldHead {
        #[command(subcommand)]
        command: crate::cli_world_head::WorldHeadCommand,
    },
    WorldDistribution {
        #[command(subcommand)]
        command: crate::cli_world_distribution::WorldDistributionCommand,
    },
    WorldMerge {
        #[command(subcommand)]
        command: crate::cli_world_merge::WorldMergeCommand,
    },
    WorldPromotion {
        #[command(subcommand)]
        command: crate::cli_world_promotion::WorldPromotionCommand,
    },
    RisingTide {
        #[command(subcommand)]
        command: crate::cli_rising_tide::input::RisingTideCommand,
    },
    MantleCoord {
        #[command(subcommand)]
        command: crate::cli_mantle_coord::input::MantleCoordCommand,
    },
    /// Export and verify the locked `molten` & `aspen` CLI and JSON/Preserves envelope contract.
    Contract {
        #[command(subcommand)]
        command: crate::cli_contract::input::ContractCommand,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Evidence {
    Qualify {
        #[arg(long)]
        source_root: std::path::PathBuf,
        #[arg(long)]
        scenario: String,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Internal peer process of a distinct-process product producer.
    #[command(hide = true)]
    QualifyPeer {
        #[arg(long)]
        role: String,
        #[arg(long)]
        run_directory: std::path::PathBuf,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Test {
    #[cfg(feature = "chaoscontrol-conformance")]
    Chaoscontrol {
        #[command(subcommand)]
        command: crate::cli_chaoscontrol::Command,
    },
    Run {
        suite: std::path::PathBuf,
        #[arg(long)]
        report_out: Option<std::path::PathBuf>,
    },
    Replay {
        report: std::path::PathBuf,
        #[arg(long)]
        failure_out: Option<std::path::PathBuf>,
    },
    ReplayFixture {
        #[command(subcommand)]
        command: crate::cli_replay_fixture::ReplayFixtureCommand,
    },
    Report {
        #[command(subcommand)]
        command: crate::cli_report::ReportCommand,
    },
    Gate {
        #[command(subcommand)]
        command: crate::cli_gate::GateCommand,
    },
    Drift {
        #[command(subcommand)]
        command: crate::cli_drift::Command,
    },
    Gateway {
        #[command(subcommand)]
        command: crate::cli_gateway::Command,
    },
    Receipt {
        #[command(subcommand)]
        command: crate::cli_receipts::ReceiptCommand,
    },
    Ledger {
        #[command(subcommand)]
        command: crate::cli_ledger::LedgerCommand,
    },
    Chain {
        #[command(subcommand)]
        command: crate::cli_ledger::ChainCommand,
    },
    Chunk {
        #[command(subcommand)]
        command: crate::cli_chunk::Top,
    },
    Storage {
        #[command(subcommand)]
        command: crate::cli_storage::Command,
    },
    Artifact {
        #[command(subcommand)]
        command: crate::cli_artifact::Command,
    },
    Schema {
        #[command(subcommand)]
        command: crate::cli_schema::Command,
    },
    Cache {
        #[command(subcommand)]
        command: crate::cli_cache::Command,
    },
    Upgrade {
        #[command(subcommand)]
        command: crate::cli_upgrade::UpgradeCommand,
    },
    Transcript {
        #[command(subcommand)]
        command: crate::cli_transcript::Command,
    },
    Rewrite {
        #[command(subcommand)]
        command: crate::cli_rewrite::RewriteCommand,
    },
    Catalog {
        #[command(subcommand)]
        command: crate::cli_catalog::Command,
    },
    Job {
        #[command(subcommand)]
        command: crate::cli_job::JobCommand,
    },
    Remote {
        #[command(subcommand)]
        command: crate::cli_remote::RemoteCommand,
    },
    Delivery {
        #[command(subcommand)]
        command: crate::cli_delivery::DeliveryCommand,
    },
    Retention {
        #[command(subcommand)]
        command: crate::cli_retention::RetentionCommand,
    },
    Provenance {
        #[command(subcommand)]
        command: crate::cli_provenance::ProvenanceCommand,
    },
    Protocol {
        #[command(subcommand)]
        command: crate::cli_protocol::ProtocolCommand,
    },
    Raft {
        #[command(subcommand)]
        command: crate::cli_raft::RaftCommand,
    },
    Plugin {
        #[command(subcommand)]
        command: crate::cli_plugin::PluginCommand,
    },
    Coordination {
        #[command(subcommand)]
        command: crate::cli_coordination::CoordinationCommand,
    },
    Secrets {
        #[command(subcommand)]
        command: crate::cli_secrets::SecretsCommand,
    },
    Service {
        #[command(subcommand)]
        command: crate::cli_service::ServiceCommand,
    },
    Vat {
        #[command(subcommand)]
        command: crate::cli_vat::VatCommand,
    },
    NixosVm {
        #[command(subcommand)]
        command: crate::cli_nixos_vm::NixosVmCommand,
    },
    Traceability {
        #[command(subcommand)]
        command: crate::cli_traceability::def::TraceabilityCommand,
    },
    ProdSoak {
        #[command(subcommand)]
        command: crate::cli_prod_soak::ProdSoakCommand,
    },
    Octet {
        #[command(subcommand)]
        command: crate::cli_octet::OctetCommand,
    },
    Node {
        #[command(subcommand)]
        command: crate::cli_node::Command,
    },
    Repro {
        #[command(subcommand)]
        command: crate::cli_repro::ReproCommand,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Runtime {
    Config {
        #[arg(long)]
        config: std::path::PathBuf,
    },
}

#[cfg(test)]
#[path = "command/tests.rs"]
mod tests;
