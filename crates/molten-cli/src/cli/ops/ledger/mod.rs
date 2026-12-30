#[path = "command.rs"]
mod def;
mod ops;

pub(crate) type LedgerCommand = def::Command;
pub(crate) type ChainCommand = def::Chain;

pub(crate) fn run_ledger_command(command: LedgerCommand) -> molten::failures::Result<()> {
    ops::run_ledger(command)
}

pub(crate) fn run_chain_command(command: ChainCommand) -> molten::failures::Result<()> {
    ops::run_chain(command)
}
