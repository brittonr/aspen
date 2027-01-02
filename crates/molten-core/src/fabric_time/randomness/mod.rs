#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod sampling;

pub use sampling::*;

const CHOICE_SAMPLE_BYTES: u64 = 8;

mod channel {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum EntropyMode {
        DeterministicSimulation,
        ProductionCryptographic,
    }

    impl EntropyMode {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::DeterministicSimulation => "deterministic-simulation",
                Self::ProductionCryptographic => "production-cryptographic",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum EntropyReplayClass {
        RecomputeFromExplicitSeed,
        SecretInputRequired,
    }

    impl EntropyReplayClass {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::RecomputeFromExplicitSeed => "recompute-from-explicit-seed",
                Self::SecretInputRequired => "secret-input-required",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EntropyStreamRequest {
        pub profile_ref: String,
        pub stream_id: String,
        pub purpose: String,
        pub capability_ref: String,
        pub generation: u64,
        pub mode: EntropyMode,
        pub explicit_simulation_seed: Option<u64>,
        pub explicit_simulation_seed_ref: Option<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EntropyStreamState {
        pub profile_ref: String,
        pub stream_id: String,
        pub purpose: String,
        pub capability_ref: String,
        pub generation: u64,
        pub mode: EntropyMode,
        pub replay_class: EntropyReplayClass,
        pub position_bytes: u64,
        pub deterministic_state: Option<u64>,
        pub deterministic_input_ref: Option<String>,
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EntropyRequest {
    Bytes { count: u64 },
    BoundedChoice { upper_exclusive: u64 },
}

impl EntropyRequest {
    pub const fn requested_bytes(self) -> u64 {
        match self {
            Self::Bytes { count } => count,
            Self::BoundedChoice { .. } => CHOICE_SAMPLE_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EntropyValue {
    Bytes(Vec<u8>),
    Choice(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntropyTransition {
    pub next: EntropyStreamState,
    pub value: EntropyValue,
    pub request_bytes: u64,
}

/// Secret-free evidence for one entropy draw. `capability_ref` binds the evidence to the capability
/// that admitted the stream, so replay can reject evidence produced under a different grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntropyEvidenceMetadata {
    pub profile_ref: String,
    pub stream_id: String,
    pub purpose: String,
    pub capability_ref: String,
    pub generation: u64,
    pub mode: EntropyMode,
    pub replay_class: EntropyReplayClass,
    pub deterministic_input_ref: Option<String>,
    pub start_position_bytes: u64,
    pub request_bytes: u64,
    pub end_position_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntropyError {
    MalformedStreamId(String),
    MalformedPurpose(String),
    MalformedCapabilityRef(String),
    ProfileMismatch,
    ZeroGeneration,
    StaleGeneration { expected: u64, actual: u64 },
    MissingSimulationSeed,
    MissingSimulationSeedRef,
    MalformedSimulationSeedRef(String),
    SeedForbiddenForProduction,
    WrongMode { expected: EntropyMode, actual: EntropyMode },
    EmptyRequest,
    InvalidChoiceBound,
    RequestLimitExceeded { actual: u64, maximum: u64 },
    TotalLimitExceeded { actual: u64, maximum: u64 },
    SuppliedByteCountMismatch { expected: u64, actual: u64 },
    Overflow,
    CapabilityMismatch { expected: String, actual: String },
}

// r[impl molten.fabric_time.entropy]
pub fn open_entropy_stream(
    profile: &super::AdmittedTimeProfile,
    active_generation: u64,
    request: &EntropyStreamRequest,
) -> Result<EntropyStreamState, EntropyError> {
    if request.profile_ref != profile.profile_ref {
        return Err(EntropyError::ProfileMismatch);
    }
    let expected_mode = match profile.kind {
        super::TimeProfileKind::Live => EntropyMode::ProductionCryptographic,
        super::TimeProfileKind::DeterministicSimulation => EntropyMode::DeterministicSimulation,
    };
    if request.mode != expected_mode {
        return Err(EntropyError::WrongMode {
            expected: expected_mode,
            actual: request.mode,
        });
    }
    if !super::valid_time_id(&request.stream_id) {
        return Err(EntropyError::MalformedStreamId(request.stream_id.clone()));
    }
    if !super::valid_time_id(&request.purpose) {
        return Err(EntropyError::MalformedPurpose(request.purpose.clone()));
    }
    if !super::valid_time_ref(&request.capability_ref) {
        return Err(EntropyError::MalformedCapabilityRef(request.capability_ref.clone()));
    }
    if request.generation == 0 {
        return Err(EntropyError::ZeroGeneration);
    }
    ensure_generation(crate::shared::GenerationCheck {
        expected: active_generation,
        actual: request.generation,
    })?;
    let (replay_class, deterministic_state, deterministic_input_ref) = match request.mode {
        EntropyMode::DeterministicSimulation => {
            let seed_ref =
                request.explicit_simulation_seed_ref.clone().ok_or(EntropyError::MissingSimulationSeedRef)?;
            if !super::valid_time_ref(&seed_ref) {
                return Err(EntropyError::MalformedSimulationSeedRef(seed_ref));
            }
            (
                EntropyReplayClass::RecomputeFromExplicitSeed,
                Some(request.explicit_simulation_seed.ok_or(EntropyError::MissingSimulationSeed)?),
                Some(seed_ref),
            )
        }
        EntropyMode::ProductionCryptographic => {
            if request.explicit_simulation_seed.is_some() || request.explicit_simulation_seed_ref.is_some() {
                return Err(EntropyError::SeedForbiddenForProduction);
            }
            (EntropyReplayClass::SecretInputRequired, None, None)
        }
    };
    debug_assert_eq!(request.generation, active_generation);
    debug_assert_eq!(deterministic_state.is_some(), deterministic_input_ref.is_some());
    Ok(EntropyStreamState {
        profile_ref: request.profile_ref.clone(),
        stream_id: request.stream_id.clone(),
        purpose: request.purpose.clone(),
        capability_ref: request.capability_ref.clone(),
        generation: request.generation,
        mode: request.mode,
        replay_class,
        position_bytes: 0,
        deterministic_state,
        deterministic_input_ref,
    })
}

// r[impl molten.fabric_time.entropy_capability_evidence]
pub fn entropy_evidence_metadata(
    previous: &EntropyStreamState,
    transition: &EntropyTransition,
) -> EntropyEvidenceMetadata {
    EntropyEvidenceMetadata {
        profile_ref: previous.profile_ref.clone(),
        stream_id: previous.stream_id.clone(),
        purpose: previous.purpose.clone(),
        capability_ref: previous.capability_ref.clone(),
        generation: previous.generation,
        mode: previous.mode,
        replay_class: previous.replay_class,
        deterministic_input_ref: previous.deterministic_input_ref.clone(),
        start_position_bytes: previous.position_bytes,
        request_bytes: transition.request_bytes,
        end_position_bytes: transition.next.position_bytes,
    }
}

/// Replay check: recorded entropy evidence must carry the capability reference of the admitted
/// stream.
// r[impl molten.fabric_time.entropy_capability_evidence]
pub fn verify_entropy_evidence_capability(
    admitted: &EntropyStreamState,
    recorded_capability_ref: &str,
) -> Result<(), EntropyError> {
    if !super::valid_time_ref(recorded_capability_ref) {
        return Err(EntropyError::MalformedCapabilityRef(recorded_capability_ref.to_string()));
    }
    if recorded_capability_ref != admitted.capability_ref {
        return Err(EntropyError::CapabilityMismatch {
            expected: admitted.capability_ref.clone(),
            actual: recorded_capability_ref.to_string(),
        });
    }
    Ok(())
}

fn ensure_generation(check: crate::shared::GenerationCheck) -> Result<(), EntropyError> {
    if check.expected != check.actual {
        return Err(EntropyError::StaleGeneration {
            expected: check.expected,
            actual: check.actual,
        });
    }
    Ok(())
}

pub use channel::*;
