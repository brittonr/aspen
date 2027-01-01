#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum TipBranchClass {
    Local,
    Candidate,
    Release,
}

impl TipBranchClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Candidate => "candidate",
            Self::Release => "release",
        }
    }

    pub fn parse(value: &str) -> Result<Self, super::TipPointerError> {
        match value {
            "local" => Ok(Self::Local),
            "candidate" => Ok(Self::Candidate),
            "release" => Ok(Self::Release),
            _ => Err(super::TipPointerError::InvalidCharacter),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum TipPurpose {
    Create,
    Advance,
    Merge,
    Recovery,
}

impl TipPurpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Advance => "advance",
            Self::Merge => "merge",
            Self::Recovery => "recovery",
        }
    }

    pub fn parse(value: &str) -> Result<Self, super::TipPointerError> {
        match value {
            "create" => Ok(Self::Create),
            "advance" => Ok(Self::Advance),
            "merge" => Ok(Self::Merge),
            "recovery" => Ok(Self::Recovery),
            _ => Err(super::TipPointerError::InvalidCharacter),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum TipSignerRole {
    Maintainer,
    Release,
    Recovery,
}

impl TipSignerRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Maintainer => "maintainer",
            Self::Release => "release",
            Self::Recovery => "recovery",
        }
    }

    pub fn parse(value: &str) -> Result<Self, super::TipPointerError> {
        match value {
            "maintainer" => Ok(Self::Maintainer),
            "release" => Ok(Self::Release),
            "recovery" => Ok(Self::Recovery),
            _ => Err(super::TipPointerError::InvalidCharacter),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TipCurrentnessClass {
    RelativeToObservedStore,
    IndependentObservation,
    WholeStoreRollbackUnproven,
}

impl TipCurrentnessClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RelativeToObservedStore => "relative-to-observed-store",
            Self::IndependentObservation => "independent-observation",
            Self::WholeStoreRollbackUnproven => "whole-store-rollback-unproven",
        }
    }
}
