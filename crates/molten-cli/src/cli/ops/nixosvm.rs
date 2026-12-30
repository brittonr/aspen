mod command;
mod io;
mod ops;

pub(crate) type NixosVmCommand = command::Command;

pub(crate) fn run_nixos_vm_command(command: NixosVmCommand) -> molten::failures::Result<()> {
    ops::commands::run(command)
}
