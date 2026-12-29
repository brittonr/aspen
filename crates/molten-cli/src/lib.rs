#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[cfg(test)]
#[path = "../../../src/test/support.rs"]
mod test_support;

mod cli;
#[path = "main/mod.rs"]
mod entrypoint;

mod cli_artifact {
    pub(crate) use crate::cli::core::artifact::*;
}
mod cli_cache {
    pub(crate) use crate::cli::core::cache::*;
}
mod cli_catalog {
    pub(crate) use crate::cli::core::catalog::*;
}
mod cli_chunk {
    pub(crate) use crate::cli::core::chunk::*;
}
mod cli_cluster {
    pub(crate) use crate::cli::ops::cluster::*;
}
mod cli_compute {
    pub(crate) use crate::cli::ops::compute::*;
}
mod cli_contract {
    pub(crate) use crate::cli::ops::contract::*;
}
pub use crate::cli::ops::compute::ComputeServeSummary;
pub use crate::cli::ops::compute::MAX_COMPUTE_TOP_RENDER_BYTES;
pub use crate::cli::ops::compute::PersistedReservation;
pub use crate::cli::ops::compute::load_live_reservations_readonly;
pub use crate::cli::ops::compute::probe_live_host_readonly;
pub use crate::cli::ops::compute::render_compute_top;
pub use crate::cli::ops::compute::render_offers_json;
pub use crate::cli::ops::compute::render_offers_text;
pub use crate::cli::ops::contract::CURRENT_JSON_ENVELOPE_ENCODING;
pub use crate::cli::ops::contract::CURRENT_PRESERVES_TEXT_ENCODING;
pub use crate::cli::ops::contract::ContractFormat;
pub use crate::cli::ops::contract::DEFAULT_CONTRACT_PATH;
pub use crate::cli::ops::contract::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING;
pub use crate::cli::ops::contract::MOLTEN_CLI_CONTRACT_SCHEMA;
pub use crate::cli::ops::contract::check_contract_bytes;
pub use crate::cli::ops::contract::check_contract_file;
pub use crate::cli::ops::contract::derive_serialized_object_keys;
pub use crate::cli::ops::contract::export_contract_json;
pub use crate::cli::ops::node::verify_mantle_trust_file_with_roots;
pub use crate::cli::runtime::rewrite::admit_source_gate_trust_v2_from_root;
mod cli_dev {
    pub(crate) use crate::cli::ops::dev::*;
}
mod cli_status {
    pub(crate) use crate::cli::ops::status::*;
}
pub use crate::cli::ops::status::ReadonlyNodeStatus;
pub use crate::cli::ops::status::inspect_node_status_readonly;
mod cli_top {
    pub(crate) use crate::cli::ops::top::*;
}
pub use crate::cli::ops::top::AspenTopSnapshot;
pub use crate::cli::ops::top::TopClusterMember;
pub use crate::cli::ops::top::TopMemberRole;
pub use crate::cli::ops::top::TopVaultStatus;
pub use crate::cli::ops::top::inspect_state_root_readonly;
pub use crate::cli::ops::top::render_aspen_top;
mod cli_trace {
    pub(crate) use crate::cli::ops::trace::*;
}
pub use crate::cli::ops::trace::TraceCapsuleKindArg;
pub use crate::cli::ops::trace::TraceDebugReport;
pub use crate::cli::ops::trace::run_trace_debug_file;
pub use crate::cli::ops::trace::seal_recorder_capsule_to_file;
mod cli_verify {
    pub(crate) use crate::cli::ops::verify::*;
}
pub use crate::cli::ops::verify::VerifyNetReport;
pub use crate::cli::ops::verify::verify_network_bind;
mod cli_coordination {
    pub(crate) use crate::cli::workflow::coordination::*;
}
mod cli_delivery {
    pub(crate) use crate::cli::workflow::delivery::*;
}
mod cli_dogfood {
    pub(crate) use crate::cli::ops::dogfood::*;
}
mod cli_drift {
    pub(crate) use crate::cli::ops::drift::*;
}
mod cli_gate {
    pub(crate) use crate::cli::evidence::gate::*;
}
mod cli_gateway {
    pub(crate) use crate::cli::ops::gateway::*;
}
mod cli_harness {
    pub(crate) use crate::cli::test::harness::*;
}
mod cli_job {
    pub(crate) use crate::cli::workflow::job::*;
}
mod cli_ledger {
    pub(crate) use crate::cli::ops::ledger::*;
}
mod cli_nixos_vm {
    pub(crate) use crate::cli::ops::nixosvm::*;
}
mod cli_node {
    pub(crate) use crate::cli::ops::node::*;
}
mod cli_octet {
    pub(crate) use crate::cli::ops::octet::*;
}
mod cli_peer {
    pub(crate) use crate::cli::ops::peer::*;
}
mod cli_plugin {
    pub(crate) use crate::cli::ops::plugin::*;
}
mod cli_prod_soak {
    pub(crate) use crate::cli::ops::prodsoak::*;
}
mod cli_protocol {
    pub(crate) use crate::cli::workflow::protocol::*;
}
mod cli_provenance {
    pub(crate) use crate::cli::workflow::provenance::*;
}
mod cli_raft {
    pub(crate) use crate::cli::runtime::raft::*;
}
#[cfg(feature = "chaoscontrol-conformance")]
mod cli_chaoscontrol {
    pub(crate) use crate::cli::evidence::chaoscontrol::*;
}
mod cli_receipts {
    pub(crate) use crate::cli::evidence::receipts::*;
}
mod cli_source_binding {
    pub(crate) use crate::cli::ops::sourcebinding::*;
}
mod cli_reliability {
    pub(crate) use crate::cli::ops::reliability::*;
}
mod cli_federation {
    pub(crate) use crate::cli::workflow::federation::*;
}
#[cfg(feature = "spacewasm-pilot")]
mod cli_pilots {
    pub(crate) use crate::cli::runtime::pilots::*;
}
mod cli_remote {
    pub(crate) use crate::cli::workflow::remote::*;
}
mod cli_replay_fixture {
    pub(crate) use crate::cli::test::replayfixture::*;
}
mod cli_report {
    pub(crate) use crate::cli::evidence::report::*;
}
mod cli_mantle_coord {
    pub(crate) use crate::cli::evidence::mantle_coord::*;
}
mod cli_rising_tide {
    pub(crate) use crate::cli::evidence::rising_tide::*;
}
mod cli_qualification {
    pub(crate) use crate::cli::evidence::qualification::*;
}
mod cli_repro {
    pub(crate) use crate::cli::runtime::repro::*;
}
mod cli_retention {
    pub(crate) use crate::cli::workflow::retention::*;
}
mod cli_rewrite {
    pub(crate) use crate::cli::runtime::rewrite::*;
}
mod cli_root {
    pub(crate) use crate::entrypoint::root::*;
}
mod cli_schema {
    pub(crate) use crate::cli::core::schema::*;
}
mod cli_secrets {
    pub(crate) use crate::cli::runtime::secrets::*;
}
mod cli_vault {
    pub(crate) use crate::cli::runtime::vault::*;
}
mod cli_service {
    pub(crate) use crate::cli::runtime::service::*;
}
mod cli_fabric_time {
    pub(crate) use crate::cli::runtime::fabric_time::*;
}
mod cli_fabric_simulation {
    pub(crate) use crate::cli::runtime::fabric_simulation::*;
}
mod cli_system_extension {
    pub(crate) use crate::cli::runtime::system_extension::*;
}
mod cli_world_commit {
    pub(crate) use crate::cli::runtime::worldcommit::*;
}
mod cli_world_snapshot {
    pub(crate) use crate::cli::runtime::worldsnapshot::*;
}
mod cli_world_authority {
    pub(crate) use crate::cli::runtime::worldauthority::*;
}
mod cli_world_head {
    pub(crate) use crate::cli::runtime::worldhead::*;
}
mod cli_world_distribution {
    pub(crate) use crate::cli::runtime::worlddistribution::*;
}
mod cli_world_merge {
    pub(crate) use crate::cli::runtime::worldmerge::*;
}
mod cli_world_promotion {
    pub(crate) use crate::cli::runtime::worldpromotion::*;
}
mod cli_world_operator {
    pub(crate) use crate::cli::runtime::world::*;
}
mod cli_storage {
    pub(crate) use crate::cli::core::storage::*;
}
mod cli_transcript {
    pub(crate) use crate::cli::core::transcript::*;
}
mod cli_traceability {
    pub(crate) use crate::cli::ops::traceability::*;
}
mod cli_upgrade {
    pub(crate) use crate::cli::runtime::upgrade::*;
}
mod cli_vat {
    pub(crate) use crate::cli::runtime::vat::*;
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

pub use crate::entrypoint::aspen::ASPEN_TOP_LEVEL_NOUNS;

#[must_use]
pub fn aspen_command() -> clap::Command {
    crate::entrypoint::aspen::command()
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
    crate::entrypoint::aspen::run()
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
