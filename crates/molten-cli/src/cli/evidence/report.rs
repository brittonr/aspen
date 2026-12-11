mod command;
mod io;
mod ops;

pub(crate) type ReportCommand = command::Command;

pub(crate) fn run_report_command(command: ReportCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
