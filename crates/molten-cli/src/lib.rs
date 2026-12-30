#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[cfg(test)]
#[path = "../../../src/test/support.rs"]
mod test_support;

#[path = "cli/mod.rs"]
mod app;
#[path = "main/mod.rs"]
mod entrypoint;

mod cli_artifact {
    pub(crate) use crate::app::core::artifact::*;
}
mod cli_cache {
    pub(crate) use crate::app::core::memo::*;
}
mod cli_catalog {
    pub(crate) use crate::app::core::index::*;
}
mod cli_chunk {
    pub(crate) use crate::app::core::chunk::*;
}
mod cli_cluster {
    pub(crate) use crate::app::ops::cohort::*;
}
mod cli_compute {
    pub(crate) use crate::app::ops::capacity::*;
}
mod cli_contract {
    pub(crate) use crate::app::ops::manifest::*;
}
pub use crate::app::engine::transform::admit_source_gate_trust_v2_from_root;
pub use crate::app::ops::capacity::ComputeServeSummary;
pub use crate::app::ops::capacity::MAX_COMPUTE_TOP_RENDER_BYTES;
pub use crate::app::ops::capacity::PersistedReservation;
pub use crate::app::ops::capacity::load_live_reservations_readonly;
pub use crate::app::ops::capacity::probe_live_host_readonly;
pub use crate::app::ops::capacity::render_compute_top;
pub use crate::app::ops::capacity::render_offers_json;
pub use crate::app::ops::capacity::render_offers_text;
pub use crate::app::ops::host::verify_mantle_trust_file_with_roots;
pub use crate::app::ops::manifest::CURRENT_JSON_ENVELOPE_ENCODING;
pub use crate::app::ops::manifest::CURRENT_PRESERVES_TEXT_ENCODING;
pub use crate::app::ops::manifest::ContractFormat;
pub use crate::app::ops::manifest::DEFAULT_CONTRACT_PATH;
pub use crate::app::ops::manifest::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING;
pub use crate::app::ops::manifest::MOLTEN_CLI_CONTRACT_SCHEMA;
pub use crate::app::ops::manifest::check_contract_bytes;
pub use crate::app::ops::manifest::check_contract_file;
pub use crate::app::ops::manifest::derive_serialized_object_keys;
pub use crate::app::ops::manifest::export_contract_json;
mod cli_dev {
    pub(crate) use crate::app::ops::sandbox::*;
}
mod cli_status {
    pub(crate) use crate::app::ops::health::*;
}
pub use crate::app::ops::health::ReadonlyNodeStatus;
pub use crate::app::ops::health::inspect_node_status_readonly;
mod cli_top {
    pub(crate) use crate::app::ops::monitor::*;
}
pub use crate::app::ops::monitor::AspenTopSnapshot;
pub use crate::app::ops::monitor::TopClusterMember;
pub use crate::app::ops::monitor::TopMemberRole;
pub use crate::app::ops::monitor::TopVaultStatus;
pub use crate::app::ops::monitor::inspect_state_root_readonly;
pub use crate::app::ops::monitor::render_aspen_top;
mod cli_trace {
    pub(crate) use crate::app::ops::blackbox::*;
}
pub use crate::app::ops::blackbox::TraceCapsuleKindArg;
pub use crate::app::ops::blackbox::TraceDebugReport;
pub use crate::app::ops::blackbox::run_trace_debug_file;
pub use crate::app::ops::blackbox::seal_recorder_capsule_to_file;
mod cli_verify {
    pub(crate) use crate::app::ops::probe::*;
}
pub use crate::app::ops::probe::VerifyNetReport;
pub use crate::app::ops::probe::verify_network_bind;
mod cli_coordination {
    pub(crate) use crate::app::flows::quorum::*;
}
mod cli_delivery {
    pub(crate) use crate::app::flows::dispatch::*;
}
mod cli_dogfood {
    pub(crate) use crate::app::ops::selfhost::*;
}
mod cli_drift {
    pub(crate) use crate::app::ops::drift::*;
}
mod cli_gate {
    pub(crate) use crate::app::evidence::qualify::*;
}
mod cli_gateway {
    pub(crate) use crate::app::ops::gateway::*;
}
mod cli_harness {
    pub(crate) use crate::app::test::runner::*;
}
mod cli_job {
    pub(crate) use crate::app::flows::task::*;
}
mod cli_ledger {
    pub(crate) use crate::app::ops::book::*;
}
mod cli_nixos_vm {
    pub(crate) use crate::app::ops::nixosvm::*;
}
mod cli_node {
    pub(crate) use crate::app::ops::host::*;
}
mod cli_octet {
    pub(crate) use crate::app::ops::lint::*;
}
mod cli_peer {
    pub(crate) use crate::app::ops::peer::*;
}
mod cli_plugin {
    pub(crate) use crate::app::ops::ext::*;
}
mod cli_prod_soak {
    pub(crate) use crate::app::ops::prodsoak::*;
}
mod cli_protocol {
    pub(crate) use crate::app::flows::wire::*;
}
mod cli_provenance {
    pub(crate) use crate::app::flows::lineage::*;
}
mod cli_raft {
    pub(crate) use crate::app::engine::consensus::*;
}
#[cfg(feature = "chaoscontrol-conformance")]
mod cli_chaoscontrol {
    pub(crate) use crate::app::evidence::chaoscontrol::*;
}
mod cli_receipts {
    pub(crate) use crate::app::evidence::attest::*;
}
mod cli_source_binding {
    pub(crate) use crate::app::ops::sourcebinding::*;
}
mod cli_reliability {
    pub(crate) use crate::app::ops::reliability::*;
}
mod cli_federation {
    pub(crate) use crate::app::flows::federation::*;
}
#[cfg(feature = "spacewasm-pilot")]
mod cli_pilots {
    pub(crate) use crate::app::engine::pilots::*;
}
mod cli_remote {
    pub(crate) use crate::app::flows::syncnet::*;
}
mod cli_replay_fixture {
    pub(crate) use crate::app::test::replayfixture::*;
}
mod cli_report {
    pub(crate) use crate::app::evidence::digest::*;
}
mod cli_mantle_coord {
    pub(crate) use crate::app::evidence::raftops::*;
}
mod cli_rising_tide {
    pub(crate) use crate::app::evidence::canary::*;
}
mod cli_qualification {
    pub(crate) use crate::app::evidence::qualification::*;
}
mod cli_repro {
    pub(crate) use crate::app::engine::recreate::*;
}
mod cli_retention {
    pub(crate) use crate::app::flows::expiry::*;
}
mod cli_rewrite {
    pub(crate) use crate::app::engine::transform::*;
}
mod cli_root {
    pub(crate) use crate::entrypoint::entry::*;
}
mod cli_schema {
    pub(crate) use crate::app::core::types::*;
}
mod cli_secrets {
    pub(crate) use crate::app::engine::creds::*;
}
mod cli_vault {
    pub(crate) use crate::app::engine::locker::*;
}
mod cli_service {
    pub(crate) use crate::app::engine::daemon::*;
}
mod cli_fabric_time {
    pub(crate) use crate::app::engine::fabric_time::*;
}
mod cli_fabric_simulation {
    pub(crate) use crate::app::engine::fabric_simulation::*;
}
mod cli_system_extension {
    pub(crate) use crate::app::engine::system_extension::*;
}
mod cli_world_commit {
    pub(crate) use crate::app::engine::worldcommit::*;
}
mod cli_world_snapshot {
    pub(crate) use crate::app::engine::worldsnapshot::*;
}
mod cli_world_authority {
    pub(crate) use crate::app::engine::worldauthority::*;
}
mod cli_world_head {
    pub(crate) use crate::app::engine::worldhead::*;
}
mod cli_world_distribution {
    pub(crate) use crate::app::engine::worlddistribution::*;
}
mod cli_world_merge {
    pub(crate) use crate::app::engine::worldmerge::*;
}
mod cli_world_promotion {
    pub(crate) use crate::app::engine::worldpromotion::*;
}
mod cli_world_operator {
    pub(crate) use crate::app::engine::world::*;
}
mod cli_storage {
    pub(crate) use crate::app::core::storage::*;
}
mod cli_transcript {
    pub(crate) use crate::app::core::history::*;
}
mod cli_traceability {
    pub(crate) use crate::app::ops::audit::*;
}
mod cli_upgrade {
    pub(crate) use crate::app::engine::rollout::*;
}
mod cli_vat {
    pub(crate) use crate::app::engine::actor::*;
}

pub(crate) type RetentionEvidenceArgs = cli_root::RetentionEvidenceArgs;
#[cfg(test)]
pub(crate) type RuntimeCommand = cli_root::RuntimeCommand;
#[cfg(test)]
pub(crate) type TestCommand = cli_root::TestCommand;

#[cfg(test)]
pub(crate) fn run_runtime_command(command: RuntimeCommand) -> molten::failures::Result<()> {
    cli_root::run_runtime_command(command)
}

#[cfg(test)]
pub(crate) fn run_test_command(command: TestCommand) -> molten::failures::Result<()> {
    cli_root::run_test_command(command)
}

pub use crate::entrypoint::front::ASPEN_TOP_LEVEL_NOUNS;

#[must_use]
pub fn aspen_command() -> clap::Command {
    crate::entrypoint::front::command()
}

#[must_use]
pub fn molten_command() -> clap::Command {
    cli_root::command()
}

pub fn run() -> molten::failures::Result<()> {
    cli_root::run()
}

pub fn run_entrypoint() -> std::process::ExitCode {
    // r[impl dev_profiling.placement]
    molten::profiling::enable_development_profiler();
    if let Err(error) = run() {
        eprintln!("error: {error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

pub fn run_aspen() -> molten::failures::Result<()> {
    crate::entrypoint::front::run()
}

pub fn run_aspen_entrypoint() -> std::process::ExitCode {
    // r[impl dev_profiling.placement]
    molten::profiling::enable_development_profiler();
    if let Err(error) = run_aspen() {
        eprintln!("error: {error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
#[path = "main/tests/mod.rs"]
mod tests;
