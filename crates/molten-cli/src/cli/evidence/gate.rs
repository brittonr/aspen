#[path = "gate/command.rs"]
mod def;
#[path = "gate/ops.rs"]
mod ops;

pub(crate) type GateCommand = def::Command;

pub(crate) fn run_gate_command(command: GateCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
