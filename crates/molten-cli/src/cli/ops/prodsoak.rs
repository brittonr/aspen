#[path = "prodsoak/command.rs"]
mod def;
mod ops;

pub(crate) type ProdSoakCommand = def::Command;

pub(crate) fn run_prod_soak_command(command: ProdSoakCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
