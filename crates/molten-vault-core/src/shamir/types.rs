//! Shamir KEK share and threshold error types.

/// Typed error returned by GF(256) Shamir KEK splitting and reconstruction.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
pub enum ThresholdError {
    InvalidParameters(alloc::string::String),
    InsufficientEntropy { required: usize, provided: usize },
    InsufficientShares { required: u8, provided: usize },
    InvalidShare(alloc::string::String),
    DuplicateShareIndex(u8),
    InconsistentShareSet(alloc::string::String),
    CommitmentMismatch,
    AllZeroKek,
}

impl core::fmt::Display for ThresholdError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidParameters(msg) | Self::InvalidShare(msg) | Self::InconsistentShareSet(msg) => {
                f.write_str(msg)
            }
            Self::InsufficientEntropy { required, provided } => {
                write!(f, "insufficient split entropy: need at least {required} bytes, got {provided}")
            }
            Self::InsufficientShares { required, provided } => {
                write!(f, "insufficient KEK shares: threshold requires {required}, got {provided}")
            }
            Self::DuplicateShareIndex(index) => {
                write!(f, "duplicate Shamir share x-coordinate index {index}")
            }
            Self::CommitmentMismatch => {
                f.write_str("reconstructed KEK failed BLAKE3 commitment verification (corrupted or mismatched share)")
            }
            Self::AllZeroKek => f.write_str("reconstructed cluster KEK must not be all-zero"),
        }
    }
}

/// One Shamir `k`-of-`n` share of the 32-byte Aspen Vault Cluster KEK.
///
/// Serializes cleanly to JSON with `#[serde(deny_unknown_fields)]`, zeroizes share payload bytes on
/// drop, and always redacts `payload` in [`core::fmt::Debug`].
#[derive(Clone)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(zeroize::Zeroize)]
#[derive(zeroize::ZeroizeOnDrop)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KekShare {
    pub schema: alloc::string::String,
    pub index: u8,
    pub threshold_k: u8,
    pub total_n: u8,
    #[serde(with = "hex_bytes_32")]
    pub payload: [u8; super::KEK_SHARE_PAYLOAD_BYTES_USIZE],
    #[serde(with = "hex_bytes_32")]
    pub commitment_blake3: [u8; 32],
}

impl KekShare {
    /// Validate structural bounds and schema tag on this share.
    ///
    /// # Errors
    /// Returns [`ThresholdError::InvalidShare`] or [`ThresholdError::InvalidParameters`] on any
    /// invariant violation.
    pub fn validate(&self) -> core::result::Result<(), ThresholdError> {
        if self.schema != super::KEK_SHARE_SCHEMA {
            return Err(ThresholdError::InvalidShare(alloc::format!(
                "unsupported KEK share schema `{}` (expected `{}`)",
                self.schema,
                super::KEK_SHARE_SCHEMA
            )));
        }
        super::validate_threshold_params(super::SplitScheme {
            threshold_k: self.threshold_k,
            total_n: self.total_n,
        })?;
        if self.index == 0 || self.index > self.total_n {
            return Err(ThresholdError::InvalidShare(alloc::format!(
                "share index {} must be in 1..={}",
                self.index,
                self.total_n
            )));
        }
        debug_assert_eq!(self.schema, super::KEK_SHARE_SCHEMA);
        debug_assert!((1..=self.total_n).contains(&self.index));
        Ok(())
    }

    /// Lowercase 64-character hex encoding of [`Self::commitment_blake3`].
    #[must_use]
    pub fn commitment_hex(&self) -> alloc::string::String {
        crate::identity::encoding::encode_lower_hex(&self.commitment_blake3)
    }
}

impl core::fmt::Debug for KekShare {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("KekShare")
            .field("schema", &self.schema)
            .field("index", &self.index)
            .field("threshold_k", &self.threshold_k)
            .field("total_n", &self.total_n)
            .field("payload", &"[REDACTED]")
            .field("commitment_blake3", &self.commitment_hex())
            .finish()
    }
}

mod hex_bytes_32 {
    pub(super) fn serialize<S>(bytes: &[u8; 32], serializer: S) -> core::result::Result<S::Ok, S::Error>
    where S: serde::Serializer {
        let mut encoded = crate::identity::encoding::encode_lower_hex(bytes);
        let result = serializer.serialize_str(&encoded);
        zeroize::Zeroize::zeroize(&mut encoded);
        result
    }

    pub(super) fn deserialize<'de, D>(deserializer: D) -> core::result::Result<[u8; 32], D::Error>
    where D: serde::Deserializer<'de> {
        let mut raw = <alloc::string::String as serde::Deserialize>::deserialize(deserializer)?;
        let decoded = crate::identity::encoding::decode_lower_hex_32(
            &raw,
            crate::identity::FieldName("KEK share 32-byte hex field"),
        )
        .map_err(serde::de::Error::custom);
        zeroize::Zeroize::zeroize(&mut raw);
        decoded
    }
}
