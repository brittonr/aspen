mod command;
mod io;
mod ops;

pub(crate) type ProtocolCommand = command::Command;

pub(crate) fn run_protocol_command(command: ProtocolCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
