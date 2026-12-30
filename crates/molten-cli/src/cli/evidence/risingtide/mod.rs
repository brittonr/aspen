//! `molten rising-tide`: Aspen-owned Rising-Tide provenance receipt emission, generation-fenced
//! `fabric_time` schedules, 9-repo × 6-column capability matrix projection, and fail-closed world
//! promotion checks.

#[path = "schedule.rs"]
mod cadence;
#[path = "evaluate.rs"]
mod evaluate;
#[path = "args.rs"]
pub(crate) mod input;
#[path = "io.rs"]
mod io;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
#[path = "emit.rs"]
mod write;

pub(crate) fn run_rising_tide_command(command: input::RisingTideCommand) -> molten::failures::Result<()> {
    match command {
        input::RisingTideCommand::Emit(args) => write::run_emit(*args),
        input::RisingTideCommand::ScheduleSet(args) => cadence::run_schedule_set(args),
        input::RisingTideCommand::ScheduleDue(args) => cadence::run_schedule_due(args),
        input::RisingTideCommand::Matrix(args) => evaluate::run_matrix(args),
        input::RisingTideCommand::PromoteCheck(args) => evaluate::run_promote_check(args),
    }
}
