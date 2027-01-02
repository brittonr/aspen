//! Checked string wrappers that admit only validated actor ids, capabilities and evidence refs.

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Deserializes a wrapper only through its checked `parse`, so serde input never bypasses
/// validation. The denial text is the shell `Failure` rendering the wrappers always produced.
macro_rules! checked_string_deserialize {
    ($wrapper:ident) => {
        impl<'de> serde::Deserialize<'de> for $wrapper {
            fn deserialize<D>(deserializer: D) -> core::result::Result<Self, D::Error>
            where D: serde::Deserializer<'de> {
                let value = <String as serde::Deserialize>::deserialize(deserializer)?;
                Self::parse(value).map_err(|error| serde::de::Error::custom(error.shell_display()))
            }
        }
    };
}

// r[impl molten.runtime_spine.admission_and_capability_hardening]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(serde::Serialize)]
#[serde(transparent)]
pub struct ActorId(String);

checked_string_deserialize!(ActorId);

impl ActorId {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        super::validate_nonempty_token(
            molten_preserves_core::view::FieldLabel("actor id"),
            &value,
            super::MAX_ACTOR_ID_BYTES,
        )?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(serde::Serialize)]
#[serde(transparent)]
pub struct Capability(String);

checked_string_deserialize!(Capability);

impl Capability {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        super::validate_nonempty_token(
            molten_preserves_core::view::FieldLabel("capability"),
            &value,
            super::MAX_CAPABILITY_BYTES,
        )?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(serde::Serialize)]
#[serde(transparent)]
pub struct EvidenceRef(String);

checked_string_deserialize!(EvidenceRef);

impl EvidenceRef {
    pub fn parse(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        crate::denial::validate_content_ref(&value)?;
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}
