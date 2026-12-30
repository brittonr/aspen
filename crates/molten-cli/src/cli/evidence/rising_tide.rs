//! `molten rising-tide`: Aspen-owned Rising-Tide provenance receipt emission, generation-fenced
//! `fabric_time` schedules, 9-repo × 6-column capability matrix projection, and fail-closed world
//! promotion checks.

pub(crate) mod args;
mod emit;
mod evaluate;
mod io;
mod schedule;
#[cfg(test)]
mod tests;

pub(crate) fn run_rising_tide_command(command: args::RisingTideCommand) -> molten::failures::Result<()> {
    match command {
        args::RisingTideCommand::Emit(args) => emit::run_emit(*args),
        args::RisingTideCommand::ScheduleSet(args) => schedule::run_schedule_set(args),
        args::RisingTideCommand::ScheduleDue(args) => schedule::run_schedule_due(args),
        args::RisingTideCommand::Matrix(args) => evaluate::run_matrix(args),
        args::RisingTideCommand::PromoteCheck(args) => evaluate::run_promote_check(args),
    }
}
