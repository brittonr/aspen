#[path = "prodsoak/command.rs"]
mod command;
#[path = "prodsoak/io.rs"]
mod io;
#[path = "prodsoak/ops.rs"]
mod ops;

pub(crate) type ProdSoakCommand = command::Command;

pub(crate) fn run_prod_soak_command(command: ProdSoakCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
