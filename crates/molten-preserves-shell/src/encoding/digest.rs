use super::*;

pub const HASH_ALGORITHM: &str = molten_preserves_core::identity::HASH_ALGORITHM;

// r[impl molten.runtime_spine.canonical_content_refs.shape]
// r[impl molten.runtime_spine.canonical_content_refs.negative_tests]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentRef(pub(crate) String);

impl ContentRef {
    pub fn parse(value: impl AsRef<str>) -> Result<Self> {
        let value = value.as_ref();
        validate_content_ref(value)?;
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl AsRef<str> for ContentRef {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl std::fmt::Display for ContentRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::str::FromStr for ContentRef {
    type Err = MoltenError;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<&str> for ContentRef {
    type Error = MoltenError;

    fn try_from(value: &str) -> std::result::Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl TryFrom<String> for ContentRef {
    type Error = MoltenError;

    fn try_from(value: String) -> std::result::Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl From<molten_preserves_core::identity::ContentRef> for ContentRef {
    fn from(reference: molten_preserves_core::identity::ContentRef) -> Self {
        Self(reference.into_string())
    }
}

impl serde::Serialize for ContentRef {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where S: serde::Serializer {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for ContentRef {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where D: serde::Deserializer<'de> {
        let value = <String as serde::Deserialize>::deserialize(deserializer)?;
        Self::parse(value).map_err(serde::de::Error::custom)
    }
}

// r[impl molten.runtime_spine.no_std_preserves_packed_kernel]
pub fn validate_content_ref(value: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| crate::bridge::refs::ref_failure(value, error))
}

pub fn content_ref_has_prefix(value: &str) -> bool {
    molten_preserves_core::identity::has_ref_prefix(value)
}

pub fn content_ref_hex(value: &str) -> Result<&str> {
    molten_preserves_core::identity::ref_digest(value).map_err(|error| crate::bridge::refs::ref_failure(value, error))
}

// r[impl molten.runtime_spine.canonical_content_refs.filename_readback]
pub fn content_ref_from_hex(hex: &str) -> Result<String> {
    let reference = format!("{}{hex}", molten_preserves_core::identity::BLAKE3_REF_PREFIX);
    molten_preserves_core::identity::ContentRef::from_hex(hex)
        .map(molten_preserves_core::identity::ContentRef::into_string)
        .map_err(|error| crate::bridge::refs::ref_failure(&reference, error))
}
