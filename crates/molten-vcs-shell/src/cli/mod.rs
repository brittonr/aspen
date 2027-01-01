//! Clap CLI command parser and dispatcher for `aspen-vcs`.

mod dispatch;
mod spec;

pub use dispatch::execute_args;
pub use dispatch::execute_args_with_clock;
pub use dispatch::run_entrypoint;
pub use spec::CobSubcommand;
pub use spec::RepositorySubcommand;
pub use spec::RootArgs;
pub use spec::WorkspaceSubcommand;
