mod command;
mod io;
mod ops;

pub(crate) type ServiceCommand = command::Command;

pub(crate) fn run_service_command(command: ServiceCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
