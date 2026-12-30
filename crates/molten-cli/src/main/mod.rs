#[path = "root.rs"]
pub(crate) mod entry;
#[path = "aspen/mod.rs"]
pub(crate) mod front;

#[cfg(test)]
pub(crate) fn run_runtime_command(command: entry::RuntimeCommand) -> molten::failures::Result<()> {
    entry::run_runtime_command(command)
}

#[cfg(test)]
pub(crate) fn run_test_command(command: entry::TestCommand) -> molten::failures::Result<()> {
    entry::run_test_command(command)
}

#[must_use]
pub fn aspen_command() -> clap::Command {
    front::command()
}

#[must_use]
pub fn molten_command() -> clap::Command {
    entry::command()
}

pub fn run() -> molten::failures::Result<()> {
    entry::run()
}

pub fn run_entrypoint() -> std::process::ExitCode {
    // r[impl dev_profiling.placement]
    molten::profiling::enable_development_profiler();
    if let Err(error) = run() {
        eprintln!("error: {error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

pub fn run_aspen() -> molten::failures::Result<()> {
    front::run()
}

pub fn run_aspen_entrypoint() -> std::process::ExitCode {
    // r[impl dev_profiling.placement]
    molten::profiling::enable_development_profiler();
    if let Err(error) = run_aspen() {
        eprintln!("error: {error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
