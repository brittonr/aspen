//! The world input: replica count, workload, seed, choice bound, fault budget, and the one
//! deliberate defect a negative fixture plants in the shell model.

/// The most client operations one world submits.
pub const MAX_WORLD_OPERATIONS: u32 = 16;
/// The most scheduler choices one run records.
pub const MAX_WORLD_CHOICES: u32 = 4_096;
/// The most activations of any one fault class in a run.
pub const MAX_FAULT_ACTIVATIONS: u32 = 64;
/// The most frames in flight; the oldest is lost when a send would exceed it.
pub const MAX_FRAMES_IN_FLIGHT: usize = 256;
/// The keys the workload cycles through; two operations on one key conflict.
pub const WORKLOAD_KEY_COUNT: u32 = 3;

/// How many times each fault class may activate in one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaultBudget {
    pub drops: u32,
    pub duplicates: u32,
    pub crashes: u32,
    pub partitions: u32,
    pub election_fires: u32,
    pub heartbeats: u32,
    pub storage_exhaustions: u32,
    pub cancellations: u32,
    pub drains: u32,
}

impl FaultBudget {
    /// Every class at its maximum: a script names each fault it activates, and settling never
    /// activates one.
    pub const fn scripted() -> Self {
        Self::uniform(MAX_FAULT_ACTIVATIONS)
    }

    const fn uniform(cap: u32) -> Self {
        Self {
            drops: cap,
            duplicates: cap,
            crashes: cap,
            partitions: cap,
            election_fires: cap,
            heartbeats: cap,
            storage_exhaustions: cap,
            cancellations: cap,
            drains: cap,
        }
    }

    /// The budget seeded exploration draws from: every fault class can occur.
    pub const fn exploration() -> Self {
        Self {
            drops: 4,
            duplicates: 3,
            crashes: 2,
            partitions: 1,
            election_fires: 4,
            heartbeats: 32,
            storage_exhaustions: 2,
            cancellations: 1,
            drains: 1,
        }
    }

    fn classes(&self) -> [(&'static str, u32); 9] {
        [
            ("drops", self.drops),
            ("duplicates", self.duplicates),
            ("crashes", self.crashes),
            ("partitions", self.partitions),
            ("election-timeouts", self.election_fires),
            ("heartbeats", self.heartbeats),
            ("storage-exhaustions", self.storage_exhaustions),
            ("cancellations", self.cancellations),
            ("drains", self.drains),
        ]
    }
}

/// A deliberate shell defect. Each one removes one guard the kernels or the shell contract require;
/// a world that runs it must be caught by an oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum FastPathDefect {
    /// The coordinator declares no active proposer, so a superquorum without the leader commits.
    MissingProposerAcknowledgement,
    /// A replica reports its order for the new view but keeps acknowledging in the old one.
    ViewStraddledAcknowledgement,
    /// The new leader admits new-view commands as soon as recovery is agreed, before its marker.
    ResumeBeforeMarker,
    /// A replica acknowledges before its acceptance record is durable.
    AcknowledgeBeforePersist,
}

impl FastPathDefect {
    pub const ALL: [Self; 4] = [
        Self::MissingProposerAcknowledgement,
        Self::ViewStraddledAcknowledgement,
        Self::ResumeBeforeMarker,
        Self::AcknowledgeBeforePersist,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingProposerAcknowledgement => "missing-proposer-acknowledgement",
            Self::ViewStraddledAcknowledgement => "view-straddled-acknowledgement",
            Self::ResumeBeforeMarker => "resume-before-marker",
            Self::AcknowledgeBeforePersist => "acknowledge-before-persist",
        }
    }
}

/// Everything one run is a function of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathWorldInput {
    pub voters: molten_raft_core::model::StaticVoterCount,
    pub operations: u32,
    pub seed: u64,
    pub max_choices: u32,
    /// `ResourceEnvelope::max_inflight_fast_attempts` of every acceptance log.
    pub inflight_bound: u32,
    /// Faults and election timeouts are eligible only on every `fault_stride`-th choice.
    pub fault_stride: u32,
    /// The client submits in order and waits for each operation to settle (see `is_submittable`).
    pub is_closed_loop_client: bool,
    pub budget: FaultBudget,
    pub defect: Option<FastPathDefect>,
}

impl FastPathWorldInput {
    /// A world for scripted schedules: the script names every timer and fault.
    pub const fn scripted(voters: molten_raft_core::model::StaticVoterCount, operations: u32) -> Self {
        Self {
            voters,
            operations,
            seed: 0,
            max_choices: MAX_WORLD_CHOICES,
            inflight_bound: MAX_WORLD_OPERATIONS,
            fault_stride: 1,
            is_closed_loop_client: false,
            budget: FaultBudget::scripted(),
            defect: None,
        }
    }

    /// A seeded world drawing from the exploration fault budget.
    pub const fn seeded(voters: molten_raft_core::model::StaticVoterCount, seed: u64) -> Self {
        Self {
            voters,
            operations: 4,
            seed,
            max_choices: 480,
            inflight_bound: 2,
            fault_stride: 8,
            is_closed_loop_client: true,
            budget: FaultBudget::exploration(),
            defect: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WorldInputIssue {
    NoOperations,
    TooManyOperations,
    NoChoices,
    TooManyChoices,
    ZeroInflightBound,
    ZeroFaultStride,
    FaultBudgetExceeded(&'static str),
}

/// Every reason the input cannot run; empty when it can.
pub fn validate_world_input(input: &FastPathWorldInput) -> Vec<WorldInputIssue> {
    let mut issues = Vec::new();
    if input.operations == 0 {
        issues.push(WorldInputIssue::NoOperations);
    }
    if input.operations > MAX_WORLD_OPERATIONS {
        issues.push(WorldInputIssue::TooManyOperations);
    }
    if input.max_choices == 0 {
        issues.push(WorldInputIssue::NoChoices);
    }
    if input.max_choices > MAX_WORLD_CHOICES {
        issues.push(WorldInputIssue::TooManyChoices);
    }
    if input.inflight_bound == 0 {
        issues.push(WorldInputIssue::ZeroInflightBound);
    }
    if input.fault_stride == 0 {
        issues.push(WorldInputIssue::ZeroFaultStride);
    }
    let over_budget = input.budget.classes().into_iter().filter(|(_, count)| *count > MAX_FAULT_ACTIVATIONS);
    issues.extend(over_budget.map(|(class, _)| WorldInputIssue::FaultBudgetExceeded(class)));
    debug_assert!(input.operations != 0 || issues.contains(&WorldInputIssue::NoOperations));
    debug_assert!(issues.len() <= 16);
    issues
}
