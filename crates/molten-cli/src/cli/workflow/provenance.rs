#[path = "provenance/command.rs"]
mod def;
#[path = "provenance/input.rs"]
mod input;
#[path = "provenance/ops.rs"]
mod ops;

const PROVENANCE_CLI_EVIDENCE_LIMIT: usize = 64;
const _: () = assert!(PROVENANCE_CLI_EVIDENCE_LIMIT <= 100_000);

pub(crate) type ProvenanceCommand = def::Command;

pub(crate) fn run_provenance_command(command: ProvenanceCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
