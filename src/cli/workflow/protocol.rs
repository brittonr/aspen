#[path = "protocol/command.rs"]
mod args;
mod command {
    pub(crate) use super::args::*;
}
#[path = "protocol/io.rs"]
mod io;
#[path = "protocol/ops.rs"]
mod ops;

pub(crate) type ProtocolCommand = command::Command;

pub(crate) fn run_protocol_command(command: ProtocolCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
