#[path = "../../../../../../src/cli/ops/dogfood/archive.rs"]
mod archive;
mod command;
#[path = "../../../../../../src/cli/ops/dogfood/io.rs"]
mod io;
mod ops;
mod signed;

pub(crate) type DogfoodCommand = command::Command;

pub(crate) fn run_dogfood_command(command: DogfoodCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
