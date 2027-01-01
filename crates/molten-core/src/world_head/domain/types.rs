#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum WorldBranchClass {
    Local,
    Candidate,
    Release,
}

impl WorldBranchClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Candidate => "candidate",
            Self::Release => "release",
        }
    }

    pub fn parse(value: &str) -> Result<Self, super::WorldHeadReferenceError> {
        match value {
            "local" => Ok(Self::Local),
            "candidate" => Ok(Self::Candidate),
            "release" => Ok(Self::Release),
            _ => Err(super::WorldHeadReferenceError::InvalidCharacter),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum WorldHeadPurpose {
    Create,
    Advance,
    Merge,
    Recovery,
}

impl WorldHeadPurpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Advance => "advance",
            Self::Merge => "merge",
            Self::Recovery => "recovery",
        }
    }

    pub fn parse(value: &str) -> Result<Self, super::WorldHeadReferenceError> {
        match value {
            "create" => Ok(Self::Create),
            "advance" => Ok(Self::Advance),
            "merge" => Ok(Self::Merge),
            "recovery" => Ok(Self::Recovery),
            _ => Err(super::WorldHeadReferenceError::InvalidCharacter),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum WorldHeadSignerRole {
    Maintainer,
    Release,
    Recovery,
}

impl WorldHeadSignerRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Maintainer => "maintainer",
            Self::Release => "release",
            Self::Recovery => "recovery",
        }
    }

    pub fn parse(value: &str) -> Result<Self, super::WorldHeadReferenceError> {
        match value {
            "maintainer" => Ok(Self::Maintainer),
            "release" => Ok(Self::Release),
            "recovery" => Ok(Self::Recovery),
            _ => Err(super::WorldHeadReferenceError::InvalidCharacter),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum WorldHeadCurrentnessClass {
    RelativeToObservedStore,
    IndependentObservation,
    WholeStoreRollbackUnproven,
}

impl WorldHeadCurrentnessClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RelativeToObservedStore => "relative-to-observed-store",
            Self::IndependentObservation => "independent-observation",
            Self::WholeStoreRollbackUnproven => "whole-store-rollback-unproven",
        }
    }
}
