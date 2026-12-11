mod archive;
mod command;
mod io;
mod ops;
mod signed;

pub(crate) type DogfoodCommand = command::Command;

pub(crate) fn run_dogfood_command(command: DogfoodCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
