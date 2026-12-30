//! `molten rising-tide`: Aspen-owned Rising-Tide provenance receipt emission, generation-fenced
//! `fabric_time` schedules, 9-repo × 6-column capability matrix projection, and fail-closed world
//! promotion checks.

#[path = "rising_tide/schedule.rs"]
mod cadence;
#[path = "rising_tide/evaluate.rs"]
mod evaluate;
#[path = "rising_tide/args.rs"]
pub(crate) mod input;
#[path = "rising_tide/io.rs"]
mod io;
#[cfg(test)]
#[path = "rising_tide/tests.rs"]
mod tests;
#[path = "rising_tide/emit.rs"]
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
