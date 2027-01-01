#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LENGTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum RootKind {
    Artifact,
    Schema,
    DurableState,
    Tasks,
    History,
    Effects,
    Scheduler,
    Time,
    Entropy,
    RuntimeProfile,
    Policy,
    AuthorityObservation,
    OpaqueMachineSnapshot,
}

impl RootKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Artifact => "artifact",
            Self::Schema => "schema",
            Self::DurableState => "durable-state",
            Self::Tasks => "tasks",
            Self::History => "history",
            Self::Effects => "effects",
            Self::Scheduler => "scheduler",
            Self::Time => "time",
            Self::Entropy => "entropy",
            Self::RuntimeProfile => "runtime-profile",
            Self::Policy => "policy",
            Self::AuthorityObservation => "authority-observation",
            Self::OpaqueMachineSnapshot => "opaque-machine-snapshot",
        }
    }

    pub fn parse(value: &str) -> Result<Self, RevisionPointerError> {
        match value {
            "artifact" => Ok(Self::Artifact),
            "schema" => Ok(Self::Schema),
            "durable-state" => Ok(Self::DurableState),
            "tasks" => Ok(Self::Tasks),
            "history" => Ok(Self::History),
            "effects" => Ok(Self::Effects),
            "scheduler" => Ok(Self::Scheduler),
            "time" => Ok(Self::Time),
            "entropy" => Ok(Self::Entropy),
            "runtime-profile" => Ok(Self::RuntimeProfile),
            "policy" => Ok(Self::Policy),
            "authority-observation" => Ok(Self::AuthorityObservation),
            "opaque-machine-snapshot" => Ok(Self::OpaqueMachineSnapshot),
            _ => Err(RevisionPointerError::UnknownRootKind(value.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevisionPointerError {
    UnsupportedAlgorithm,
    WrongDigestLength { actual: usize, expected: usize },
    InvalidDigestSpelling,
    EmptySourceId,
    SourceIdTooLong { actual: usize, maximum: usize },
    InvalidSourceId,
    UnknownRootKind(String),
    UnsupportedVersion(String),
    UnsupportedProfileKind(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct CanonicalDigest(String);

impl CanonicalDigest {
    pub(super) fn new(value: impl Into<String>) -> Result<Self, RevisionPointerError> {
        let value = value.into();
        validate_digest(&value)?;
        Ok(Self(value))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

digest_reference!(WorldCommitRef);
digest_reference!(SnapshotProfileRef);
digest_reference!(SnapshotCohortRef);
digest_reference!(ArtifactRootRef);
digest_reference!(SchemaRootRef);
digest_reference!(DurableStateRootRef);
digest_reference!(TaskRootRef);
digest_reference!(HistoryRootRef);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RevisionVersion {
    V1,
}

impl RevisionVersion {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1 => "v1",
        }
    }

    pub fn parse(value: &str) -> Result<Self, RevisionPointerError> {
        match value {
            "v1" => Ok(Self::V1),
            _ => Err(RevisionPointerError::UnsupportedVersion(value.to_string())),
        }
    }
}

pub(crate) fn validate_source_id(value: &str) -> Result<(), RevisionPointerError> {
    if value.is_empty() {
        return Err(RevisionPointerError::EmptySourceId);
    }
    if value.len() > super::constants::MAX_WORLD_COMMIT_SOURCE_ID_BYTES {
        return Err(RevisionPointerError::SourceIdTooLong {
            actual: value.len(),
            maximum: super::constants::MAX_WORLD_COMMIT_SOURCE_ID_BYTES,
        });
    }
    let is_valid = value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(RevisionPointerError::InvalidSourceId);
    }
    Ok(())
}

fn validate_digest(value: &str) -> Result<(), RevisionPointerError> {
    let Some(hex) = value.strip_prefix(BLAKE3_PREFIX) else {
        return Err(RevisionPointerError::UnsupportedAlgorithm);
    };
    if hex.len() != BLAKE3_HEX_LENGTH {
        return Err(RevisionPointerError::WrongDigestLength {
            actual: hex.len(),
            expected: BLAKE3_HEX_LENGTH,
        });
    }
    if !hex.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')) {
        return Err(RevisionPointerError::InvalidDigestSpelling);
    }
    Ok(())
}
