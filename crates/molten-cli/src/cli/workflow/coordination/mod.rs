#[path = "command.rs"]
mod def;
mod io;
#[path = "bounded.rs"]
mod limit;
mod ops;

pub(crate) type CoordinationCommand = def::Command;

pub(crate) fn run_coordination_command(command: CoordinationCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
