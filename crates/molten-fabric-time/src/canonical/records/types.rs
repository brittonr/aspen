#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub profile: crate::AdmittedTimeProfile,
    pub profile_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    pub time: crate::TimeValue,
    pub value_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duration {
    pub duration: crate::CheckedDuration,
    pub value_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EventKind {
    ClockAnomaly,
    Timer,
    Scheduler,
    Entropy,
    Deadline,
    Lease,
    Fault,
    Conformance,
}

impl EventKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClockAnomaly => "clock-anomaly",
            Self::Timer => "timer",
            Self::Scheduler => "scheduler",
            Self::Entropy => "entropy",
            Self::Deadline => "deadline",
            Self::Lease => "lease",
            Self::Fault => "fault",
            Self::Conformance => "conformance",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub evidence_ref: String,
    pub profile_ref: String,
    pub kind: EventKind,
    pub generation: u64,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub profile_ref: String,
    pub profile_kind: String,
    pub generation: u64,
    pub initial_state_ref: String,
    pub scheduler_trace_ref: String,
    pub entropy_trace_ref: String,
    pub fault_plan_ref: String,
    pub terminal_outcome_ref: String,
    pub final_time_ticks: u64,
    pub timer_events: u64,
    pub scheduler_events: u64,
    pub entropy_events: u64,
    pub deadline_lease_events: u64,
    pub fault_events: u64,
    pub live_clock_observed: bool,
    pub shared_conformance_passed: bool,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<crate::TimeNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub report_ref: String,
    pub report: RunReport,
    pub value: preserves::IOValue,
}
