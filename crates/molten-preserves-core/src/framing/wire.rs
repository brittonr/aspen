//! Canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope` framing and strict
//! fail-closed decoding.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

/// Canonical wire format identifier for Kamacite Preserves v2 envelopes.
pub const KAMACITE_PRESERVES_FORMAT_V2: &str = "kamacite-preserves-packed-canonical-v2";
/// Canonical Preserves record label for Kamacite `vein_envelope` records.
pub const VEIN_ENVELOPE_RECORD_LABEL: &str = "vein_envelope";
/// Domain tag separating `vein_envelope` payload digests from plain value hashes.
pub const VEIN_ENVELOPE_DIGEST_DOMAIN: &str = "kamacite.vein_envelope.payload.v2";
/// Default upper bound (4 MiB) on canonical `vein_envelope` wire inputs.
pub const MAX_VEIN_ENVELOPE_BYTES: u64 = 4 * 1024 * 1024;

const VEIN_ENVELOPE_ARITY: u64 = 5;

/// Fail-closed validation or decode error for a Kamacite `vein_envelope`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum VeinEnvelopeError {
    Decode(crate::reader::failure::DecodeError),
    NotVeinEnvelopeRecord,
    UnsupportedFormat {
        expected: &'static str,
        actual: alloc::string::String,
    },
    EmptyField(&'static str),
    SchemaMismatch {
        expected: alloc::string::String,
        actual: alloc::string::String,
    },
    DomainMismatch {
        expected: alloc::string::String,
        actual: alloc::string::String,
    },
    InvalidPayloadDigest(super::checksum::CanonicalDigestError),
    PayloadDigestMismatch {
        expected: alloc::string::String,
        actual: alloc::string::String,
    },
    MalformedField(&'static str),
}

impl core::fmt::Display for VeinEnvelopeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Decode(error) => write!(formatter, "non-canonical or invalid packed preserves envelope: {error}"),
            Self::NotVeinEnvelopeRecord => {
                write!(
                    formatter,
                    "expected <{VEIN_ENVELOPE_RECORD_LABEL} ...> record with {VEIN_ENVELOPE_ARITY} fields"
                )
            }
            Self::UnsupportedFormat { expected, actual } => {
                write!(formatter, "unsupported vein_envelope format `{actual}`; expected `{expected}`")
            }
            Self::EmptyField(field) => write!(formatter, "vein_envelope field `{field}` must not be empty"),
            Self::SchemaMismatch { expected, actual } => {
                write!(formatter, "vein_envelope schema mismatch: expected `{expected}`, got `{actual}`")
            }
            Self::DomainMismatch { expected, actual } => {
                write!(formatter, "vein_envelope domain mismatch: expected `{expected}`, got `{actual}`")
            }
            Self::InvalidPayloadDigest(error) => {
                write!(formatter, "vein_envelope payload_digest is not canonical: {error}")
            }
            Self::PayloadDigestMismatch { expected, actual } => {
                write!(formatter, "vein_envelope payload_digest mismatch: expected `{expected}`, got `{actual}`")
            }
            Self::MalformedField(field) => write!(formatter, "vein_envelope field `{field}` has invalid type"),
        }
    }
}

impl core::error::Error for VeinEnvelopeError {}

impl crate::fault::Classified for VeinEnvelopeError {
    fn failure_kind(&self) -> crate::fault::FailureKind {
        match self {
            Self::Decode(error) => match error.class() {
                crate::reader::failure::DecodeErrorClass::Malformed => crate::fault::FailureKind::Preserves,
                crate::reader::failure::DecodeErrorClass::Limit
                | crate::reader::failure::DecodeErrorClass::NonCanonical => crate::fault::FailureKind::InvalidHarness,
            },
            Self::NotVeinEnvelopeRecord
            | Self::UnsupportedFormat { .. }
            | Self::EmptyField(_)
            | Self::SchemaMismatch { .. }
            | Self::DomainMismatch { .. }
            | Self::InvalidPayloadDigest(_)
            | Self::PayloadDigestMismatch { .. }
            | Self::MalformedField(_) => crate::fault::FailureKind::InvalidHarness,
        }
    }
}

/// Verified, canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
///
/// Layout on the wire:
/// `<vein_envelope "kamacite-preserves-packed-canonical-v2" schema_id domain_tag payload
/// payload_digest>`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VeinEnvelope {
    schema_id: alloc::string::String,
    domain_tag: alloc::string::String,
    payload: crate::model::PackedValue,
    payload_digest: super::checksum::CanonicalBlake3Hex,
    envelope_digest: super::checksum::CanonicalBlake3Hex,
    canonical_bytes: alloc::vec::Vec<u8>,
}

impl VeinEnvelope {
    /// Seals `payload` inside a canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope`
    /// with a domain-separated BLAKE3 payload digest and canonical envelope digest.
    pub fn seal(
        scope: super::EnvelopeScope<'_>,
        payload: crate::model::PackedValue,
    ) -> Result<Self, VeinEnvelopeError> {
        validate_scope(scope)?;

        let payload_bytes = crate::writer::encode_canonical(&payload);
        let payload_digest = compute_payload_digest(scope, &payload_bytes)?;
        let envelope_value = crate::model::PackedValue::symbol_record(VEIN_ENVELOPE_RECORD_LABEL, alloc::vec![
            crate::model::PackedValue::string(KAMACITE_PRESERVES_FORMAT_V2),
            crate::model::PackedValue::string(scope.schema_id),
            crate::model::PackedValue::string(scope.domain_tag),
            payload.clone(),
            crate::model::PackedValue::string(payload_digest.as_hex()),
        ]);
        let canonical_bytes = crate::writer::encode_canonical(&envelope_value);
        let envelope_digest = super::checksum::CanonicalBlake3Hex::of_bytes(&canonical_bytes);
        debug_assert!(!canonical_bytes.is_empty());
        debug_assert!(!scope.schema_id.trim().is_empty());

        Ok(Self {
            schema_id: alloc::string::String::from(scope.schema_id),
            domain_tag: alloc::string::String::from(scope.domain_tag),
            payload,
            payload_digest,
            envelope_digest,
            canonical_bytes,
        })
    }

    /// Strictly decodes and verifies a canonical `kamacite-preserves-packed-canonical-v2`
    /// `vein_envelope`, rejecting non-canonical encodings, trailing bytes, uppercase or
    /// double-prefixed digests, and tampered payloads fail-closed.
    pub fn decode_canonical(bytes: &[u8], limits: &crate::reader::DecodeLimits) -> Result<Self, VeinEnvelopeError> {
        let value = crate::reader::decode_canonical(bytes, limits).map_err(VeinEnvelopeError::Decode)?;
        let fields = value
            .symbol_record_fields(VEIN_ENVELOPE_RECORD_LABEL, VEIN_ENVELOPE_ARITY)
            .ok_or(VeinEnvelopeError::NotVeinEnvelopeRecord)?;

        let format = fields[0].as_str().ok_or(VeinEnvelopeError::MalformedField("format"))?;
        if format != KAMACITE_PRESERVES_FORMAT_V2 {
            return Err(VeinEnvelopeError::UnsupportedFormat {
                expected: KAMACITE_PRESERVES_FORMAT_V2,
                actual: alloc::string::String::from(format),
            });
        }

        let schema_id = fields[1].as_str().ok_or(VeinEnvelopeError::MalformedField("schema_id"))?;
        let domain_tag = fields[2].as_str().ok_or(VeinEnvelopeError::MalformedField("domain_tag"))?;
        let scope = super::EnvelopeScope { schema_id, domain_tag };
        validate_scope(scope)?;

        let payload = fields[3].clone();
        let claimed_digest_raw = fields[4].as_str().ok_or(VeinEnvelopeError::MalformedField("payload_digest"))?;
        let claimed_digest = super::checksum::CanonicalBlake3Hex::parse_bare(claimed_digest_raw)
            .map_err(VeinEnvelopeError::InvalidPayloadDigest)?;

        let payload_bytes = crate::writer::encode_canonical(&payload);
        let expected_digest = compute_payload_digest(scope, &payload_bytes)?;
        if !claimed_digest.ct_eq(&expected_digest) {
            return Err(VeinEnvelopeError::PayloadDigestMismatch {
                expected: alloc::string::String::from(expected_digest.as_hex()),
                actual: alloc::string::String::from(claimed_digest.as_hex()),
            });
        }

        let envelope_digest = super::checksum::CanonicalBlake3Hex::of_bytes(bytes);
        debug_assert_eq!(format, KAMACITE_PRESERVES_FORMAT_V2);
        debug_assert!(claimed_digest.ct_eq(&expected_digest));
        Ok(Self {
            schema_id: alloc::string::String::from(schema_id),
            domain_tag: alloc::string::String::from(domain_tag),
            payload,
            payload_digest: claimed_digest,
            envelope_digest,
            canonical_bytes: bytes.to_vec(),
        })
    }

    /// Strictly decodes and verifies a `vein_envelope`, additionally requiring exact `schema_id`
    /// and `domain_tag` matches.
    pub fn decode_canonical_for_schema(
        bytes: &[u8],
        expected: super::EnvelopeScope<'_>,
        limits: &crate::reader::DecodeLimits,
    ) -> Result<Self, VeinEnvelopeError> {
        let envelope = Self::decode_canonical(bytes, limits)?;
        if envelope.schema_id != expected.schema_id {
            return Err(VeinEnvelopeError::SchemaMismatch {
                expected: alloc::string::String::from(expected.schema_id),
                actual: envelope.schema_id,
            });
        }
        if envelope.domain_tag != expected.domain_tag {
            return Err(VeinEnvelopeError::DomainMismatch {
                expected: alloc::string::String::from(expected.domain_tag),
                actual: envelope.domain_tag,
            });
        }
        Ok(envelope)
    }

    /// Returns the default bounded limits for in-memory Kamacite v2 envelopes (4 MiB cap).
    pub const fn default_limits() -> crate::reader::DecodeLimits {
        crate::reader::DecodeLimits {
            max_bytes: MAX_VEIN_ENVELOPE_BYTES,
            max_depth: crate::reader::IN_MEMORY_MAX_DEPTH,
            max_nodes: 262_144,
            max_container_items: 65_536,
        }
    }

    pub fn format(&self) -> &'static str {
        KAMACITE_PRESERVES_FORMAT_V2
    }

    pub fn schema_id(&self) -> &str {
        &self.schema_id
    }

    pub fn domain_tag(&self) -> &str {
        &self.domain_tag
    }

    pub fn payload(&self) -> &crate::model::PackedValue {
        &self.payload
    }

    pub fn payload_digest(&self) -> &super::checksum::CanonicalBlake3Hex {
        &self.payload_digest
    }

    pub fn envelope_digest(&self) -> &super::checksum::CanonicalBlake3Hex {
        &self.envelope_digest
    }

    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }

    /// Re-encodes the envelope in canonical packed form (guaranteed byte-identical to
    /// [`Self::canonical_bytes`]).
    pub fn to_canonical_bytes(&self) -> alloc::vec::Vec<u8> {
        self.canonical_bytes.clone()
    }
}

fn validate_scope(scope: super::EnvelopeScope<'_>) -> Result<(), VeinEnvelopeError> {
    for (field, value) in [("schema_id", scope.schema_id), ("domain_tag", scope.domain_tag)] {
        if value.trim().is_empty() || value.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) {
            return Err(VeinEnvelopeError::EmptyField(field));
        }
    }
    Ok(())
}

/// Computes the domain-separated payload digest over `(KAMACITE_PRESERVES_FORMAT_V2, schema_id,
/// domain_tag, payload_canonical_bytes)` using length-prefixed framing.
fn compute_payload_digest(
    scope: super::EnvelopeScope<'_>,
    payload_canonical_bytes: &[u8],
) -> Result<super::checksum::CanonicalBlake3Hex, VeinEnvelopeError> {
    let mut hasher = blake3::Hasher::new_derive_key(VEIN_ENVELOPE_DIGEST_DOMAIN);
    hash_len_prefixed(&mut hasher, KAMACITE_PRESERVES_FORMAT_V2.as_bytes())?;
    hash_len_prefixed(&mut hasher, scope.schema_id.as_bytes())?;
    hash_len_prefixed(&mut hasher, scope.domain_tag.as_bytes())?;
    hash_len_prefixed(&mut hasher, payload_canonical_bytes)?;
    Ok(super::checksum::CanonicalBlake3Hex::from_hash(hasher.finalize()))
}

fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) -> Result<(), VeinEnvelopeError> {
    let len = u64::try_from(bytes.len()).map_err(|_| VeinEnvelopeError::MalformedField("length"))?;
    hasher.update(&len.to_be_bytes());
    hasher.update(bytes);
    Ok(())
}
