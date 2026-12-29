//! Locked `molten` & `aspen` CLI and JSON/Preserves contract exporter and drift checker.
//!
//! Exposes `molten contract export --format json [--check]` (and `aspen policy contract export`)
//! producing and verifying `contracts/molten-cli-contract.v1.json` for build-time validation by
//! `onixcomputer/onix-core`.
// r[impl molten.contracts.locked_cli_and_json_export]

mod args;
mod check;
mod schema;
mod surfaces;

pub(crate) use self::args::ContractCommand;
pub use self::args::ContractFormat;
pub use self::check::check_contract_bytes;
pub use self::check::check_contract_file;
pub use self::check::export_contract_json;
pub use self::schema::CURRENT_JSON_ENVELOPE_ENCODING;
pub use self::schema::CURRENT_PRESERVES_TEXT_ENCODING;
pub use self::schema::DEFAULT_CONTRACT_PATH;
pub use self::schema::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING;
pub use self::schema::MOLTEN_CLI_CONTRACT_SCHEMA;
pub use self::schema::derive_serialized_object_keys;

pub(crate) fn run(command: ContractCommand) -> molten::failures::Result<()> {
    match command {
        ContractCommand::Export(args) => check::run_export(args),
    }
}
