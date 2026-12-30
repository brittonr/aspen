#[path = "command.rs"]
mod def;
mod ops;
#[path = "input.rs"]
mod params;

pub(crate) type RewriteCommand = def::Command;
pub use self::ops::admit_source_gate_trust_v2_from_root;

pub(crate) fn run_rewrite_command(command: RewriteCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
