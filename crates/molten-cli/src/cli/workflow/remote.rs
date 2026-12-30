#[path = "remote/command.rs"]
mod def;
#[path = "remote/ops.rs"]
mod ops;
#[path = "remote/session.rs"]
pub(crate) mod session;

pub(crate) type RemoteCommand = def::Command;
pub(crate) type RemoteEnvelopeCommand = def::EnvelopeCommand;

pub(crate) fn run_remote_command(command: RemoteCommand) -> molten::failures::Result<()> {
    ops::run(command)
}

pub(crate) fn remote_dataspace_gate_summary(value: &preserves::IOValue) -> molten::failures::Result<String> {
    ops::remote_dataspace_gate_summary(value)
}
