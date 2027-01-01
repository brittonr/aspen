//! Safety invariant violations and top-level error types for [`super`].

/// Safety and determinism invariant violations detected by the chaos oracle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvariantViolation {
    SplitBrain {
        actor_id: String,
        tick: u64,
        first_owner: String,
        first_epoch: u64,
        second_owner: String,
        second_epoch: u64,
    },
    NonMonotonicEpoch {
        actor_id: String,
        previous_epoch: u64,
        observed_epoch: u64,
    },
    LinearizabilityViolation {
        actor_id: String,
        detail: String,
    },
    UnauthorizedEffectBypass {
        actor_id: String,
        effect_id: String,
    },
    SnapshotCorruptionDetected {
        actor_id: String,
        expected_digest: String,
        observed_digest: String,
    },
    DuplicateSideEffectDetected {
        actor_id: String,
        command_id: String,
        first_node: String,
        second_node: String,
    },
    MissingMandatoryMilestone(&'static str),
}

/// Top-level errors returned by the chaos harness.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ChaosHarnessError {
    InvalidReproToken(String),
    InvalidLeaseTicks,
    InvalidSeedCount(u64),
    InvariantFailed {
        repro_token: String,
        violation: Box<InvariantViolation>,
    },
    DeterminismDivergence {
        repro_token: String,
        first_digest: String,
        second_digest: String,
    },
}

impl std::fmt::Display for ChaosHarnessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidReproToken(tok) => write!(f, "invalid chaos repro token '{tok}'"),
            Self::InvalidLeaseTicks => f.write_str("lease_ticks must be strictly positive"),
            Self::InvalidSeedCount(count) => write!(f, "seed_count {count} exceeds platform allocation capacity"),
            Self::InvariantFailed { repro_token, violation } => {
                write!(f, "chaos invariant failed ({repro_token}): {violation:?}")
            }
            Self::DeterminismDivergence {
                repro_token,
                first_digest,
                second_digest,
            } => write!(f, "replay determinism diverged ({repro_token}): {first_digest} != {second_digest}"),
        }
    }
}

impl std::error::Error for ChaosHarnessError {}
