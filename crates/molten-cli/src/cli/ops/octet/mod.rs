mod baseline;
#[path = "command.rs"]
mod def;
mod ops;

pub(crate) type OctetCommand = def::Command;

pub(crate) fn run_octet_command(command: OctetCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
