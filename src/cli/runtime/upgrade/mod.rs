mod command;
mod io;
mod ops;

pub(crate) type UpgradeCommand = command::Command;

pub(crate) fn run_upgrade_command(command: UpgradeCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
