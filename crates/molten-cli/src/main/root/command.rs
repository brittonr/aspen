#[derive(Debug, clap::Parser)]
#[command(name = "molten", version, about = "Aspen distributed runtime (development preview)")]
pub(super) struct RootParser {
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
        command: crate::cli_world_operator::OperatorCommand,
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

#[path = "command/subcommands.rs"]
mod subcommands;

pub(crate) type Evidence = self::subcommands::Evidence;
pub(crate) type Runtime = self::subcommands::Runtime;
pub(crate) type Test = self::subcommands::Test;

#[cfg(test)]
#[path = "command/tests.rs"]
mod tests;
