pub(crate) mod command;
mod io;
mod ops;

pub(crate) type ReplayFixtureCommand = command::Top;

pub(crate) fn run_replay_fixture_command(command: ReplayFixtureCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
