mod command;
mod io;
mod ops;

pub(crate) type GateCommand = command::Command;

pub(crate) fn run_gate_command(command: GateCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
