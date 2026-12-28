pub(crate) mod command;
mod filter;
mod io;
mod ops;

pub(crate) type Command = command::Command;

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    ops::run(command)
}
