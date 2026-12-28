//! `molten rising-tide`: Aspen-owned Rising-Tide provenance receipt emission, generation-fenced
//! `fabric_time` schedules, 9-repo × 6-column capability matrix projection, and fail-closed world
//! promotion checks.

mod args;
mod emit;
mod evaluate;
mod io;
mod schedule;
#[cfg(test)]
mod tests;

pub(crate) use args::RisingTideCommand;

pub(crate) fn run_rising_tide_command(command: RisingTideCommand) -> molten::failures::Result<()> {
    match command {
        RisingTideCommand::Emit(args) => emit::run_emit(*args),
        RisingTideCommand::ScheduleSet(args) => schedule::run_schedule_set(args),
        RisingTideCommand::ScheduleDue(args) => schedule::run_schedule_due(args),
        RisingTideCommand::Matrix(args) => evaluate::run_matrix(args),
        RisingTideCommand::PromoteCheck(args) => evaluate::run_promote_check(args),
    }
}
