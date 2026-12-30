//! Generation-fenced Rising-Tide schedules, `DurableScheduleV1` bridge, and host eligibility
//! evaluation.

#[path = "schedule/eval.rs"]
mod eval;
#[path = "schedule/model.rs"]
mod model;

pub use eval::HostCapabilityProfile;
pub use eval::ScheduleEvaluation;
pub use eval::ScheduleSkipReason;
pub use eval::SkippedSchedule;
pub use eval::claim_schedule_window;
pub use eval::evaluate_due_schedules;
pub use model::DurableScheduleV1;
pub use model::RisingTideCatchUpPolicy;
pub use model::RisingTideSchedule;
