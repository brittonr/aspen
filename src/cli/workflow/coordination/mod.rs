mod bounded;
mod command;
mod io;
mod ops;

pub(crate) type CoordinationCommand = command::Command;

pub(crate) fn run_coordination_command(command: CoordinationCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
