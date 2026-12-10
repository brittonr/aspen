#[path = "command.rs"]
mod syntax;
mod command {
    pub(crate) use super::syntax::*;
}
#[path = "io.rs"]
mod io;
#[path = "ops.rs"]
mod ops;

pub(crate) type LedgerCommand = command::Command;
pub(crate) type ChainCommand = command::Chain;

pub(crate) fn run_ledger_command(command: LedgerCommand) -> molten::failures::Result<()> {
    ops::run_ledger(command)
}

pub(crate) fn run_chain_command(command: ChainCommand) -> molten::failures::Result<()> {
    ops::run_chain(command)
}
