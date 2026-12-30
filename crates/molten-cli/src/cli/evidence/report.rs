#[path = "report/command.rs"]
mod def;
#[path = "report/ops.rs"]
mod ops;

pub(crate) type ReportCommand = def::Command;

pub(crate) fn run_report_command(command: ReportCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
