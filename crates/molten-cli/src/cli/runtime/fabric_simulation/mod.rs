pub(crate) mod command;
mod ops;

pub(crate) fn run_command(command: command::ScenarioAction) -> molten::failures::Result<()> {
    match command {
        command::ScenarioAction::Preflight => ops::run::preflight(),
        command::ScenarioAction::Run { out } => ops::run::run(out),
        command::ScenarioAction::Replay { report } => ops::run::replay(report),
        command::ScenarioAction::Shrink { out } => ops::run::shrink(out),
        command::ScenarioAction::Inspect { report } => ops::run::inspect(report),
        command::ScenarioAction::Export { out } => ops::run::export(out),
    }
}
