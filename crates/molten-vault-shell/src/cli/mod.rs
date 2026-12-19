//! Standalone CLI parser and command runner for the minimal-TCB `aspen-vault` binary.

mod runner;
pub mod spec;

pub use runner::run_command;
pub use runner::run_entrypoint;
pub use spec::RootArgs;
pub use spec::ServeOptions;
pub use spec::VaultSubcommand;
