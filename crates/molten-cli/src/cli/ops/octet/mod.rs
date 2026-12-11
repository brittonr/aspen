mod baseline;
mod command;
mod io;
mod ops;

pub(crate) type OctetCommand = command::Command;

pub(crate) fn run_octet_command(command: OctetCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
