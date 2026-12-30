//! `molten mantle-coord`: Aspen-owned Mantle GC lease pinning, fail-closed GC plan safety checks
//! with generation-fenced receipt claims, and fleet-wide Flake-Replay / Debug-Snapshot indexing.

#[path = "mantle_coord/lease.rs"]
mod hold;
#[path = "mantle_coord/args.rs"]
pub(crate) mod input;
#[path = "mantle_coord/io.rs"]
mod io;
#[path = "mantle_coord/replay.rs"]
mod journal;
#[path = "mantle_coord/gc.rs"]
mod reclaim;
#[cfg(test)]
#[path = "mantle_coord/tests.rs"]
mod tests;

pub(crate) fn run_mantle_coord_command(command: input::MantleCoordCommand) -> molten::failures::Result<()> {
    match command {
        input::MantleCoordCommand::LeasePin(args) => hold::run_lease_pin(args),
        input::MantleCoordCommand::GcPlanCheck(args) => reclaim::run_gc_plan_check(args),
        input::MantleCoordCommand::ReplayRecord(args) => journal::run_replay_record(args),
        input::MantleCoordCommand::ReplayList(args) => journal::run_replay_list(args),
    }
}
