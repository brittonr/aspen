mod command;
mod io;
mod ops;
pub(crate) mod session;

pub(crate) type RemoteCommand = command::Command;
pub(crate) type RemoteEnvelopeCommand = command::EnvelopeCommand;

pub(crate) fn run_remote_command(command: RemoteCommand) -> molten::failures::Result<()> {
    ops::run(command)
}

pub(crate) fn remote_dataspace_gate_summary(value: &preserves::IOValue) -> molten::failures::Result<String> {
    ops::remote_dataspace_gate_summary(value)
}
