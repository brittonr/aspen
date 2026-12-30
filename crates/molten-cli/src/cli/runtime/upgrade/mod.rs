#[path = "command.rs"]
mod def;
mod ops;

pub(crate) type UpgradeCommand = def::Command;

pub(crate) fn run_upgrade_command(command: UpgradeCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
