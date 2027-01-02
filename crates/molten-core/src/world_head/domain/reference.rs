#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

macro_rules! digest_reference {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, TipPointerError> {
                let value = value.into();
                validate_digest_pointer(&value)?;
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

digest_reference!(WorldHeadPolicyRef);
digest_reference!(WorldHeadClaimRef);
digest_reference!(WorldHeadStatementRef);
digest_reference!(WorldHeadAuthorityRef);
digest_reference!(WorldHeadCurrentnessRef);
digest_reference!(WorldHeadAuthenticationDecisionRef);
digest_reference!(WorldHeadTransitionRef);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TipBranchId(String);

impl TipBranchId {
    pub fn new(value: impl Into<String>) -> Result<Self, TipPointerError> {
        let value = value.into();
        validate_branch_id(&value)?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Display for TipBranchId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TipPointerError {
    Empty,
    TooLong,
    InvalidCharacter,
    InvalidDigest,
    UnsafeSegment,
}

impl core::fmt::Display for TipPointerError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl core::error::Error for TipPointerError {}

fn validate_digest_pointer(value: &str) -> Result<(), TipPointerError> {
    const BLAKE3_PREFIX: &str = "blake3:";
    const BLAKE3_HEX_LENGTH: usize = 64;
    let Some(digest) = value.strip_prefix(BLAKE3_PREFIX) else {
        return Err(TipPointerError::InvalidDigest);
    };
    if digest.len() != BLAKE3_HEX_LENGTH {
        return Err(TipPointerError::InvalidDigest);
    }
    if !digest.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) {
        return Err(TipPointerError::InvalidDigest);
    }
    Ok(())
}

fn validate_branch_id(value: &str) -> Result<(), TipPointerError> {
    if value.is_empty() {
        return Err(TipPointerError::Empty);
    }
    if value.len() > super::MAX_WORLD_BRANCH_ID_BYTES {
        return Err(TipPointerError::TooLong);
    }
    if value.starts_with('/')
        || value.ends_with('/')
        || value.split('/').any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(TipPointerError::UnsafeSegment);
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.' | b'/'))
    {
        return Err(TipPointerError::InvalidCharacter);
    }
    debug_assert!(!value.is_empty() && value.len() <= super::MAX_WORLD_BRANCH_ID_BYTES);
    debug_assert!(!value.starts_with('/') && !value.ends_with('/'));
    Ok(())
}
