pub(crate) mod command;
mod ops;

pub(crate) type PluginCommand = command::Top;

pub(crate) fn run_plugin_command(command: PluginCommand) -> molten::failures::Result<()> {
    match command {
        PluginCommand::Install {
            manifest,
            registry,
            out,
        } => ops::install(ops::InstallInput {
            manifest,
            registry,
            out,
        }),
        PluginCommand::RunFixture { state_root, out } => ops::run_fixture(ops::FixtureInput { state_root, out }),
        PluginCommand::Show { artifact } => ops::show(artifact),
    }
}
