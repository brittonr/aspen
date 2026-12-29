mod command;
mod input;
mod ops;

pub(crate) type RewriteCommand = command::Command;
pub use self::ops::admit_source_gate_trust_v2_from_root;

pub(crate) fn run_rewrite_command(command: RewriteCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
