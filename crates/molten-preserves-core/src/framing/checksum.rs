//! Strict canonical lowercase 64-hex BLAKE3 digest validation and domain-separated hashing.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

/// Short prefix accepted only when explicitly declared by a wire schema (`b3:<64 lowercase hex>`).
pub const B3_SHORT_PREFIX: &str = "b3:";
/// Canonical long content-ref prefix (`blake3:<64 lowercase hex>`).
pub const BLAKE3_LONG_PREFIX: &str = crate::identity::BLAKE3_REF_PREFIX;
/// Exact length in ASCII characters of a lowercase hexadecimal BLAKE3 digest.
pub const BLAKE3_HEX_LEN: usize = crate::identity::BLAKE3_HEX_LEN;

/// Wire prefix policy for validating a BLAKE3 hexadecimal digest string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[octet::sealed_enum]
pub enum DigestPrefixPolicy {
    /// Reject any prefix; require exactly 64 lowercase hex characters.
    BareOnly,
    /// Accept either bare 64 lowercase hex or a single `b3:` prefix (reject `b3:b3:` and
    /// `blake3:`).
    OptionalSingleB3,
    /// Require exactly one `b3:` prefix followed by 64 lowercase hex characters.
    RequiredB3,
    /// Require exactly one `blake3:` prefix followed by 64 lowercase hex characters.
    RequiredBlake3,
}

/// Fail-closed validation error for canonical lowercase 64-hex BLAKE3 digests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[octet::sealed_enum]
pub enum CanonicalDigestError {
    Empty,
    DuplicatePrefix,
    MissingPrefix,
    UnexpectedPrefix,
    InvalidLength,
    UppercaseHex,
    InvalidHexChar,
}

impl core::fmt::Display for CanonicalDigestError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Empty => formatter.write_str("canonical BLAKE3 digest must not be empty"),
            Self::DuplicatePrefix => formatter.write_str("canonical BLAKE3 digest has a duplicate prefix"),
            Self::MissingPrefix => formatter.write_str("canonical BLAKE3 digest is missing required prefix"),
            Self::UnexpectedPrefix => formatter.write_str("canonical BLAKE3 digest has an unexpected prefix"),
            Self::InvalidLength => {
                write!(formatter, "canonical BLAKE3 digest must be exactly {BLAKE3_HEX_LEN} lowercase hex chars")
            }
            Self::UppercaseHex => formatter.write_str("canonical BLAKE3 digest must use lowercase hex only"),
            Self::InvalidHexChar => formatter.write_str("canonical BLAKE3 digest contains non-hex characters"),
        }
    }
}

impl core::error::Error for CanonicalDigestError {}

impl crate::fault::Classified for CanonicalDigestError {
    fn failure_kind(&self) -> crate::fault::FailureKind {
        crate::fault::FailureKind::InvalidHarness
    }
}

/// Validated canonical lowercase 64-character hexadecimal BLAKE3 digest (stored without prefix).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalBlake3Hex(alloc::string::String);

impl CanonicalBlake3Hex {
    /// Parses a bare 64-character lowercase hex digest, rejecting any prefix or uppercase digits.
    pub fn parse_bare(raw: &str) -> Result<Self, CanonicalDigestError> {
        Self::parse_with_policy(raw, DigestPrefixPolicy::BareOnly)
    }

    /// Parses a digest according to `policy`, strictly rejecting duplicate prefixes (`b3:b3:`,
    /// `blake3:blake3:`, mixed prefixes), uppercase hex, wrong lengths, and non-hex characters.
    pub fn parse_with_policy(raw: &str, policy: DigestPrefixPolicy) -> Result<Self, CanonicalDigestError> {
        let bare = validate_blake3_hex_with_policy(raw, policy)?;
        Ok(Self(alloc::string::String::from(bare)))
    }

    /// Wraps a `blake3::Hash` in canonical lowercase 64-hex representation.
    pub fn from_hash(hash: blake3::Hash) -> Self {
        Self(alloc::string::String::from(hash.to_hex().as_str()))
    }

    /// Computes the plain canonical BLAKE3 digest of `bytes`.
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self::from_hash(blake3::hash(bytes))
    }

    /// Computes the canonical BLAKE3 digest over the canonical packed bytes of `value`.
    pub fn of_packed_value(value: &crate::model::PackedValue) -> Self {
        Self::of_bytes(&crate::writer::encode_canonical(value))
    }

    /// Computes a domain-separated BLAKE3 digest using `blake3::Hasher::new_derive_key(domain)`.
    pub fn domain_derive(domain: &str, bytes: &[u8]) -> Self {
        domain_blake3_hex(domain, bytes)
    }

    /// Returns the bare 64-character lowercase hex string.
    pub fn as_hex(&self) -> &str {
        &self.0
    }

    /// Formats with a single `b3:` prefix (`b3:<64 lowercase hex>`).
    pub fn to_b3_prefixed(&self) -> alloc::string::String {
        let mut out = alloc::string::String::with_capacity(B3_SHORT_PREFIX.len().saturating_add(BLAKE3_HEX_LEN));
        out.push_str(B3_SHORT_PREFIX);
        out.push_str(&self.0);
        out
    }

    /// Formats with the canonical `blake3:` prefix (`blake3:<64 lowercase hex>`).
    pub fn to_blake3_prefixed(&self) -> alloc::string::String {
        let mut out = alloc::string::String::with_capacity(BLAKE3_LONG_PREFIX.len().saturating_add(BLAKE3_HEX_LEN));
        out.push_str(BLAKE3_LONG_PREFIX);
        out.push_str(&self.0);
        out
    }

    /// Converts into an Aspen [`crate::identity::ContentRef`] (`blake3:<64 lowercase hex>`).
    pub fn to_content_ref(&self) -> crate::identity::ContentRef {
        // `self.0` is already validated as 64 lowercase hex chars.
        match crate::identity::ContentRef::from_hex(&self.0) {
            Ok(content_ref) => content_ref,
            Err(_) => crate::identity::ContentRef::of_bytes(&[]),
        }
    }

    /// Constant-time equality comparison against another [`CanonicalBlake3Hex`].
    pub fn ct_eq(&self, other: &Self) -> bool {
        constant_time_eq(self.0.as_bytes(), other.0.as_bytes())
    }
}

impl core::fmt::Display for CanonicalBlake3Hex {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Validates `raw` under `policy` and returns the bare 64-character lowercase hex slice.
pub fn validate_blake3_hex_with_policy(raw: &str, policy: DigestPrefixPolicy) -> Result<&str, CanonicalDigestError> {
    if raw.is_empty() {
        return Err(CanonicalDigestError::Empty);
    }
    let bare = strip_prefix_checked(raw, policy)?;
    validate_bare_hex(bare)?;
    Ok(bare)
}

fn strip_prefix_checked(raw: &str, policy: DigestPrefixPolicy) -> Result<&str, CanonicalDigestError> {
    if has_duplicate_prefix(raw) {
        return Err(CanonicalDigestError::DuplicatePrefix);
    }
    let bare = match policy {
        DigestPrefixPolicy::BareOnly => {
            if has_any_digest_prefix(raw) {
                return Err(CanonicalDigestError::UnexpectedPrefix);
            }
            raw
        }
        DigestPrefixPolicy::OptionalSingleB3 => {
            if raw.starts_with(BLAKE3_LONG_PREFIX) {
                return Err(CanonicalDigestError::UnexpectedPrefix);
            }
            raw.strip_prefix(B3_SHORT_PREFIX).unwrap_or(raw)
        }
        DigestPrefixPolicy::RequiredB3 => raw.strip_prefix(B3_SHORT_PREFIX).ok_or_else(|| {
            if raw.starts_with(BLAKE3_LONG_PREFIX) {
                CanonicalDigestError::UnexpectedPrefix
            } else {
                CanonicalDigestError::MissingPrefix
            }
        })?,
        DigestPrefixPolicy::RequiredBlake3 => raw.strip_prefix(BLAKE3_LONG_PREFIX).ok_or_else(|| {
            if raw.starts_with(B3_SHORT_PREFIX) {
                CanonicalDigestError::UnexpectedPrefix
            } else {
                CanonicalDigestError::MissingPrefix
            }
        })?,
    };
    debug_assert!(bare.len() <= raw.len());
    debug_assert!(!has_any_digest_prefix(bare));
    Ok(bare)
}

fn has_any_digest_prefix(raw: &str) -> bool {
    raw.starts_with(B3_SHORT_PREFIX) || raw.starts_with(BLAKE3_LONG_PREFIX)
}

fn has_duplicate_prefix(raw: &str) -> bool {
    let rest = if let Some(after_b3) = raw.strip_prefix(B3_SHORT_PREFIX) {
        after_b3
    } else if let Some(after_blake3) = raw.strip_prefix(BLAKE3_LONG_PREFIX) {
        after_blake3
    } else {
        return false;
    };
    has_any_digest_prefix(rest)
}

fn validate_bare_hex(hex: &str) -> Result<(), CanonicalDigestError> {
    if hex.len() != BLAKE3_HEX_LEN {
        return Err(CanonicalDigestError::InvalidLength);
    }
    for byte in hex.bytes() {
        if byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte) {
            continue;
        }
        if (b'A'..=b'F').contains(&byte) {
            return Err(CanonicalDigestError::UppercaseHex);
        }
        return Err(CanonicalDigestError::InvalidHexChar);
    }
    Ok(())
}

/// Computes a domain-separated 32-byte BLAKE3 digest using BLAKE3 key-derivation mode.
pub fn domain_blake3_bytes(domain: &str, payload: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(payload);
    *hasher.finalize().as_bytes()
}

/// Computes a domain-separated canonical lowercase 64-hex BLAKE3 digest.
pub fn domain_blake3_hex(domain: &str, payload: &[u8]) -> CanonicalBlake3Hex {
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(payload);
    CanonicalBlake3Hex::from_hash(hasher.finalize())
}

/// Computes a domain-separated canonical lowercase 64-hex BLAKE3 digest over the canonical packed
/// Preserves bytes of `value`.
pub fn domain_value_digest(domain: &str, value: &crate::model::PackedValue) -> CanonicalBlake3Hex {
    let bytes = crate::writer::encode_canonical(value);
    domain_blake3_hex(domain, &bytes)
}

/// Computes a domain-separated symmetric keyed-BLAKE3 MAC using a derived 32-byte subkey.
pub fn keyed_domain_mac(domain: &str, key_material: &[u8; 32], message: &[u8]) -> [u8; 32] {
    let subkey = blake3::derive_key(domain, key_material);
    *blake3::keyed_hash(&subkey, message).as_bytes()
}

/// Constant-time byte-slice equality comparison.
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&lhs, &rhs) in left.iter().zip(right.iter()) {
        diff |= lhs ^ rhs;
    }
    diff == 0
}
