mod command;
mod io;
mod ops;

pub(crate) type DeliveryCommand = command::Command;

pub(crate) fn run_delivery_command(command: DeliveryCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
