//! Standalone CLI parser and command runner for the minimal-TCB `aspen-vault` binary.

mod ops;
mod runner;
pub mod spec;
#[cfg(test)]
mod tests;

pub use runner::run_command;
pub use runner::run_entrypoint;
pub use spec::AuthoritySubcommand;
pub use spec::RootArgs;
