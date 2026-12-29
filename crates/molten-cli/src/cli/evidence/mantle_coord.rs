//! `molten mantle-coord`: Aspen-owned Mantle GC lease pinning, fail-closed GC plan safety checks
//! with generation-fenced receipt claims, and fleet-wide Flake-Replay / Debug-Snapshot indexing.

mod args;
mod gc;
mod io;
mod lease;
mod replay;
#[cfg(test)]
mod tests;

pub(crate) use args::HOST_GC_FENCE_SCHEMA;
pub(crate) use args::HostGcFenceState;
pub(crate) use args::MantleCoordCommand;

pub(crate) fn run_mantle_coord_command(command: MantleCoordCommand) -> molten::failures::Result<()> {
    match command {
        MantleCoordCommand::LeasePin(args) => lease::run_lease_pin(args),
        MantleCoordCommand::GcPlanCheck(args) => gc::run_gc_plan_check(args),
        MantleCoordCommand::ReplayRecord(args) => replay::run_replay_record(args),
        MantleCoordCommand::ReplayList(args) => replay::run_replay_list(args),
    }
}
