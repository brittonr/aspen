//! Locked `molten` & `aspen` CLI and JSON/Preserves contract exporter and drift checker.
//!
//! Exposes `molten contract export --format json [--check]` (and `aspen policy contract export`)
//! producing and verifying `contracts/molten-cli-contract.v1.json` for build-time validation by
//! `onixcomputer/onix-core`.
// r[impl molten.contracts.locked_cli_and_json_export]

#[path = "args.rs"]
pub(crate) mod input;
#[path = "schema.rs"]
mod model;
#[path = "surfaces.rs"]
mod surfaces;
#[path = "check.rs"]
mod verify;

pub use self::input::ContractFormat;
pub use self::model::CURRENT_JSON_ENVELOPE_ENCODING;
pub use self::model::CURRENT_PRESERVES_TEXT_ENCODING;
pub use self::model::DEFAULT_CONTRACT_PATH;
pub use self::model::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING;
pub use self::model::MOLTEN_CLI_CONTRACT_SCHEMA;
pub use self::model::derive_serialized_object_keys;
pub use self::verify::check_contract_bytes;
pub use self::verify::check_contract_file;
pub use self::verify::export_contract_json;

pub(crate) fn run(command: input::ContractCommand) -> molten::failures::Result<()> {
    match command {
        input::ContractCommand::Export(args) => verify::run_export(args),
    }
}
