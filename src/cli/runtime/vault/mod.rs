//! `molten vault` CLI subcommands for operating the native Aspen Vault Authority.

pub(crate) mod command;
mod ops;

pub(crate) use command::VaultCommand;
pub(crate) use ops::run_vault_command;
