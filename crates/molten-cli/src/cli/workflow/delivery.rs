#[path = "delivery/command.rs"]
mod def;
#[path = "delivery/ops.rs"]
mod ops;

pub(crate) type DeliveryCommand = def::Command;

pub(crate) fn run_delivery_command(command: DeliveryCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
