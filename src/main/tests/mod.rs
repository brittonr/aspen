mod core;
mod job;
mod ops;

pub(in crate::tests) use self::ops::helpers::*;
pub(in crate::tests) use super::*;

pub(crate) fn temp_dir(label: &str) -> crate::test_support::ProcessWorkspace {
    crate::test_support::process_workspace(label).expect("create isolated process workspace")
}

pub(in crate::tests) type Path = std::path::Path;
pub(in crate::tests) type PathBuf = std::path::PathBuf;
pub(in crate::tests) type MoltenError = molten::error::Failure;
pub(in crate::tests) type Result<T> = molten::error::Result<T>;
pub(in crate::tests) type Top = crate::cli_chunk::Top;
pub(in crate::tests) type CoordinationCommand = crate::cli_coordination::CoordinationCommand;
pub(in crate::tests) type DeliveryCommand = crate::cli_delivery::DeliveryCommand;
pub(in crate::tests) type DogfoodCommand = crate::cli_dogfood::DogfoodCommand;
pub(in crate::tests) type GateCommand = crate::cli_gate::GateCommand;
pub(in crate::tests) type JobCommand = crate::cli_job::JobCommand;
pub(in crate::tests) type ChainCommand = crate::cli_ledger::ChainCommand;
pub(in crate::tests) type PluginCommand = crate::cli_plugin::PluginCommand;
pub(in crate::tests) type ProtocolCommand = crate::cli_protocol::ProtocolCommand;
pub(in crate::tests) type ProvenanceCommand = crate::cli_provenance::ProvenanceCommand;
pub(in crate::tests) type RaftCommand = crate::cli_raft::RaftCommand;
pub(in crate::tests) type ReceiptCommand = crate::cli_receipts::ReceiptCommand;
pub(in crate::tests) type ReceiptsCommand = crate::cli_receipts::ReceiptsCommand;
pub(in crate::tests) type RemoteCommand = crate::cli_remote::RemoteCommand;
pub(in crate::tests) type RemoteEnvelopeCommand = crate::cli_remote::RemoteEnvelopeCommand;
pub(in crate::tests) type ReproCommand = crate::cli_repro::ReproCommand;
pub(in crate::tests) type RetentionCommand = crate::cli_retention::RetentionCommand;
pub(in crate::tests) type RewriteCommand = crate::cli_rewrite::RewriteCommand;
pub(in crate::tests) type SecretsCommand = crate::cli_secrets::SecretsCommand;
pub(in crate::tests) type ServiceCommand = crate::cli_service::ServiceCommand;
pub(in crate::tests) type UpgradeCommand = crate::cli_upgrade::UpgradeCommand;

pub(in crate::tests) const PASS_EVIDENCE_PURPOSE: &str = molten::evidence::PASS_EVIDENCE_PURPOSE;
pub(in crate::tests) const COORDINATION_DUPLICATE_REPLAY_TRANSITION: &str = "duplicate-replay";

pub(in crate::tests) mod fs {
    pub(in crate::tests) fn create_dir_all(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::create_dir_all(path)
    }

    pub(in crate::tests) fn read(path: impl AsRef<std::path::Path>) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    pub(in crate::tests) fn read_dir(path: impl AsRef<std::path::Path>) -> std::io::Result<std::fs::ReadDir> {
        std::fs::read_dir(path)
    }

    pub(in crate::tests) fn read_to_string(path: impl AsRef<std::path::Path>) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }

    pub(in crate::tests) fn write(
        path: impl AsRef<std::path::Path>,
        contents: impl AsRef<[u8]>,
    ) -> std::io::Result<()> {
        std::fs::write(path, contents)
    }
}

pub(in crate::tests) fn canonical_hash(value: &preserves::IOValue) -> Result<String> {
    molten::preserves_rail::canonical_hash(value)
}

pub(in crate::tests) fn parse_text(source: &str) -> Result<preserves::IOValue> {
    molten::preserves_rail::parse_text(source)
}

pub(in crate::tests) fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten::preserves_rail::record(label, fields)
}

pub(in crate::tests) fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten::preserves_rail::string(value)
}

pub(in crate::tests) fn to_text(value: &preserves::IOValue) -> Result<String> {
    molten::preserves_rail::to_text(value)
}

pub(in crate::tests) fn failure_value(
    phase: &str,
    error: &MoltenError,
    diagnostics: Vec<preserves::IOValue>,
) -> preserves::IOValue {
    molten::harness::failure_value(phase, error, diagnostics)
}

pub(in crate::tests) fn parse_failure(value: &preserves::IOValue) -> Result<molten::harness::Failure> {
    molten::harness::parse_failure(value)
}

pub(in crate::tests) fn parse_repro_bundle(value: &preserves::IOValue) -> Result<molten::harness::ReproBundle> {
    molten::harness::parse_repro_bundle(value)
}

pub(in crate::tests) fn run(command: Top) -> Result<()> {
    crate::cli_chunk::run(command)
}

pub(in crate::tests) fn run_coordination_command(command: CoordinationCommand) -> Result<()> {
    crate::cli_coordination::run_coordination_command(command)
}

pub(in crate::tests) fn run_delivery_command(command: DeliveryCommand) -> Result<()> {
    crate::cli_delivery::run_delivery_command(command)
}

pub(in crate::tests) fn run_dogfood_command(command: DogfoodCommand) -> Result<()> {
    crate::cli_dogfood::run_dogfood_command(command)
}

pub(in crate::tests) fn run_gate_command(command: GateCommand) -> Result<()> {
    crate::cli_gate::run_gate_command(command)
}

pub(in crate::tests) fn run_job_command(command: JobCommand) -> Result<()> {
    crate::cli_job::run_job_command(command)
}

pub(in crate::tests) fn run_chain_command(command: ChainCommand) -> Result<()> {
    crate::cli_ledger::run_chain_command(command)
}

pub(in crate::tests) fn run_plugin_command(command: PluginCommand) -> Result<()> {
    crate::cli_plugin::run_plugin_command(command)
}

pub(in crate::tests) fn run_protocol_command(command: ProtocolCommand) -> Result<()> {
    crate::cli_protocol::run_protocol_command(command)
}

pub(in crate::tests) fn run_provenance_command(command: ProvenanceCommand) -> Result<()> {
    crate::cli_provenance::run_provenance_command(command)
}

pub(in crate::tests) fn run_raft_command(command: RaftCommand) -> Result<()> {
    crate::cli_raft::run_raft_command(command)
}

pub(in crate::tests) fn run_receipt_command(command: ReceiptCommand) -> Result<()> {
    crate::cli_receipts::run_receipt_command(command)
}

pub(in crate::tests) fn run_receipts_command(command: ReceiptsCommand) -> Result<()> {
    crate::cli_receipts::run_receipts_command(command)
}

pub(in crate::tests) fn run_remote_command(command: RemoteCommand) -> Result<()> {
    crate::cli_remote::run_remote_command(command)
}

pub(in crate::tests) fn run_repro_command(command: ReproCommand) -> Result<()> {
    crate::cli_repro::run_repro_command(command)
}

pub(in crate::tests) fn run_retention_command(command: RetentionCommand) -> Result<()> {
    crate::cli_retention::run_retention_command(command)
}

pub(in crate::tests) fn run_rewrite_command(command: RewriteCommand) -> Result<()> {
    crate::cli_rewrite::run_rewrite_command(command)
}

pub(in crate::tests) fn run_secrets_command(command: SecretsCommand) -> Result<()> {
    crate::cli_secrets::run_secrets_command(command)
}

pub(in crate::tests) fn run_service_command(command: ServiceCommand) -> Result<()> {
    crate::cli_service::run_service_command(command)
}

pub(in crate::tests) fn run_upgrade_command(command: UpgradeCommand) -> Result<()> {
    crate::cli_upgrade::run_upgrade_command(command)
}

pub(in crate::tests) fn cli_synthetic_ref(label: &str) -> Result<String> {
    canonical_hash(&record("remote-cli-ref", vec![string(label)]))
}

pub(in crate::tests) fn read_preserves_file(path: &Path) -> Result<preserves::IOValue> {
    let text = fs::read_to_string(path).map_err(MoltenError::from)?;
    parse_text(&text)
}

pub(in crate::tests) fn write_file(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(MoltenError::from)?;
    }
    fs::write(path, contents).map_err(MoltenError::from)
}
