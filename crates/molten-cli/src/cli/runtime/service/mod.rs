#[path = "command.rs"]
mod def;
mod io;
mod ops;

pub(crate) type ServiceCommand = def::Command;

pub(crate) fn run_service_command(command: ServiceCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
