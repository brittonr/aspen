#[path = "nixosvm/command.rs"]
mod def;
mod io;
mod ops;

pub(crate) type NixosVmCommand = def::Command;

pub(crate) fn run_nixos_vm_command(command: NixosVmCommand) -> molten::failures::Result<()> {
    ops::commands::run(command)
}
