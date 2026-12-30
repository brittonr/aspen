#[path = "command.rs"]
mod def;
mod io;
mod ops;

pub(crate) type RaftCommand = def::Command;

pub(crate) fn run_raft_command(command: RaftCommand) -> molten::failures::Result<()> {
    ops::run(command)
}
