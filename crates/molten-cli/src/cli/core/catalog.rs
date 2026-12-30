#[path = "catalog/command.rs"]
pub(crate) mod def;
#[path = "catalog/filter.rs"]
mod filter;
#[path = "catalog/io.rs"]
mod io;
#[path = "catalog/ops.rs"]
mod ops;

pub(crate) type Command = def::Command;

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    ops::run(command)
}
