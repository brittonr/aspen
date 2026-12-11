mod command;
mod io;
mod ops;

pub(crate) type Top = command::Top;

pub(crate) fn run(command: Top) -> molten::failures::Result<()> {
    ops::run(command)
}
