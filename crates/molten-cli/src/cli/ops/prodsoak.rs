mod command;
mod io;
mod ops;

pub(crate) type ProdSoakCommand = command::Command;

pub(crate) fn run_prod_soak_command(command: ProdSoakCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
