#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

macro_rules! digest_reference {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, JoinReferenceError> {
                let value = value.into();
                validate_digest_reference(&value)?;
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

digest_reference!(WorldMergeProfileRef);
digest_reference!(WorldMergeSchemaRef);
digest_reference!(WorldMigrationPlanRef);
digest_reference!(WorldMergeHandlerRef);
digest_reference!(WorldMergePolicyRef);
digest_reference!(WorldMergePlanRef);
digest_reference!(WorldMergeConflictRef);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinReferenceError {
    InvalidDigest,
}

impl core::fmt::Display for JoinReferenceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl core::error::Error for JoinReferenceError {}

fn validate_digest_reference(value: &str) -> Result<(), JoinReferenceError> {
    const BLAKE3_PREFIX: &str = "blake3:";
    const BLAKE3_HEX_LENGTH: usize = 64;
    let digest = value.strip_prefix(BLAKE3_PREFIX).ok_or(JoinReferenceError::InvalidDigest)?;
    if digest.len() != BLAKE3_HEX_LENGTH
        || !digest.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(JoinReferenceError::InvalidDigest);
    }
    Ok(())
}
