//! `molten mantle-coord`: Aspen-owned Mantle GC lease pinning, fail-closed GC plan safety checks
//! with generation-fenced receipt claims, and fleet-wide Flake-Replay / Debug-Snapshot indexing.

pub(crate) mod args;
mod gc;
mod io;
mod lease;
mod replay;
#[cfg(test)]
mod tests;

pub(crate) fn run_mantle_coord_command(command: args::MantleCoordCommand) -> molten::failures::Result<()> {
    match command {
        args::MantleCoordCommand::LeasePin(args) => lease::run_lease_pin(args),
        args::MantleCoordCommand::GcPlanCheck(args) => gc::run_gc_plan_check(args),
        args::MantleCoordCommand::ReplayRecord(args) => replay::run_replay_record(args),
        args::MantleCoordCommand::ReplayList(args) => replay::run_replay_list(args),
    }
}
