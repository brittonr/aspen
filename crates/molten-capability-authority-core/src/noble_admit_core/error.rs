//! Fail-closed error types for `noble-admit-core` trust-root admission.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]

/// Fail-closed admission error returned by `noble-admit-core`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum NobleAdmitError {
    InvalidTrustAnchor(&'static str),
    ParentAnchorNotCompiled,
    EmptyPinnedRootSet,
    PinnedRootSetTooLarge {
        max_roots: u64,
    },
    Envelope(molten_preserves_core::kamacite_v2::VeinEnvelopeError),
    InvalidDigest {
        field: &'static str,
        error: molten_preserves_core::kamacite_v2::CanonicalDigestError,
    },
    MalformedClaim(&'static str),
    UntrustedSignerRootMismatch {
        expected_root_fingerprint: alloc::string::String,
        claimed_signer_fingerprint: alloc::string::String,
    },
    UntrustedSignerNotInPinnedSet {
        claimed_signer_fingerprint: alloc::string::String,
    },
    NonAsymmetricSchemeDenied,
    SignatureVerificationFailed(&'static str),
}

impl From<molten_preserves_core::kamacite_v2::VeinEnvelopeError> for NobleAdmitError {
    fn from(error: molten_preserves_core::kamacite_v2::VeinEnvelopeError) -> Self {
        Self::Envelope(error)
    }
}

impl core::fmt::Display for NobleAdmitError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidTrustAnchor(detail) => write!(formatter, "invalid pinned trust anchor: {detail}"),
            Self::ParentAnchorNotCompiled => {
                formatter.write_str("attested store root requires a CompiledAnchor parent (trust-on-file is forbidden)")
            }
            Self::EmptyPinnedRootSet => formatter.write_str("pinned trust root set must not be empty"),
            Self::PinnedRootSetTooLarge { max_roots } => {
                write!(formatter, "pinned trust root set exceeds maximum bound of {max_roots} anchors")
            }
            Self::Envelope(error) => write!(formatter, "source-gate-trust envelope rejected: {error}"),
            Self::InvalidDigest { field, error } => {
                write!(formatter, "source-gate-trust digest `{field}` is not canonical: {error}")
            }
            Self::MalformedClaim(detail) => write!(formatter, "malformed source-gate-trust claim: {detail}"),
            Self::UntrustedSignerRootMismatch {
                expected_root_fingerprint,
                claimed_signer_fingerprint,
            } => write!(
                formatter,
                "untrusted signer root mismatch: pinned root `{expected_root_fingerprint}` != claimed `{claimed_signer_fingerprint}`"
            ),
            Self::UntrustedSignerNotInPinnedSet {
                claimed_signer_fingerprint,
            } => write!(
                formatter,
                "untrusted signer `{claimed_signer_fingerprint}` is not present in pinned trust root set"
            ),
            Self::NonAsymmetricSchemeDenied => formatter.write_str(
                "non-asymmetric verification scheme denied fail-closed: TCB admission requires asymmetric public-key signatures",
            ),
            Self::SignatureVerificationFailed(detail) => {
                write!(formatter, "source-gate-trust signature verification failed under PinnedTrustRoot: {detail}")
            }
        }
    }
}

impl core::error::Error for NobleAdmitError {}

impl molten_preserves_core::fault::Classified for NobleAdmitError {
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        match self {
            Self::Envelope(error) => error.failure_kind(),
            Self::InvalidTrustAnchor(_)
            | Self::ParentAnchorNotCompiled
            | Self::EmptyPinnedRootSet
            | Self::PinnedRootSetTooLarge { .. }
            | Self::InvalidDigest { .. }
            | Self::MalformedClaim(_)
            | Self::UntrustedSignerRootMismatch { .. }
            | Self::UntrustedSignerNotInPinnedSet { .. }
            | Self::NonAsymmetricSchemeDenied
            | Self::SignatureVerificationFailed(_) => molten_preserves_core::fault::FailureKind::InvalidHarness,
        }
    }
}
