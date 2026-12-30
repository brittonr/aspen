#[path = "command.rs"]
pub(crate) mod command;
mod ops;

pub(crate) fn run_command(command: command::ScenarioAction) -> molten::failures::Result<()> {
    match command {
        command::ScenarioAction::Preflight => ops::exec::preflight(),
        command::ScenarioAction::Run { out } => ops::exec::run(out),
        command::ScenarioAction::Replay { report } => ops::exec::replay(report),
        command::ScenarioAction::Shrink { out } => ops::exec::shrink(out),
        command::ScenarioAction::Inspect { report } => ops::exec::inspect(report),
        command::ScenarioAction::Export { out } => ops::exec::export(out),
    }
}
