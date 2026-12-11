mod command;
mod io;
mod ops;

pub(crate) type RaftCommand = command::Command;

pub(crate) fn run_raft_command(command: RaftCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
