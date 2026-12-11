mod command;
mod input;
mod io;
mod ops;

pub(crate) type RewriteCommand = command::Command;

pub(crate) fn run_rewrite_command(command: RewriteCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
