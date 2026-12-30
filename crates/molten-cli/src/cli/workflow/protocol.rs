#[path = "protocol/command.rs"]
mod def;
#[path = "protocol/io.rs"]
mod io;
#[path = "protocol/ops.rs"]
mod ops;

pub(crate) type ProtocolCommand = def::Command;

pub(crate) fn run_protocol_command(command: ProtocolCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
