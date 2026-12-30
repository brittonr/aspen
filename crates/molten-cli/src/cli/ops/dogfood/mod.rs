mod archive;
#[path = "command.rs"]
mod def;
mod io;
mod ops;
mod signed;

pub(crate) type DogfoodCommand = def::Command;

pub(crate) fn run_dogfood_command(command: DogfoodCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
