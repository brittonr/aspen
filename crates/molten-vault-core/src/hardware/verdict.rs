//! Status, request, outcome, failure, and zeroizing unsealed signer key types.

use super::*;

/// Fail-closed hardware-rooted UKI + GF(256) threshold unseal verdict.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[octet::sealed_enum]
pub enum UkiThresholdStatus {
    /// Measured UKI hash matched `ApprovedUkiPolicy` AND `>= k` valid GF(256) Shamir shares
    /// reconstructed and verified the Cluster KEK.
    UnsealedAttested,
    /// Measured UKI hash was missing, malformed, unenrolled, or not in `ApprovedUkiPolicy`.
    UnapprovedUkiRejected,
    /// Fewer than `k` valid GF(256) Shamir shares were presented or KEK reconstruction failed.
    InsufficientThresholdShares,
}

impl UkiThresholdStatus {
    /// Stable uppercase status token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnsealedAttested => "UNSEALED_ATTESTED",
            Self::UnapprovedUkiRejected => "UNAPPROVED_UKI_REJECTED",
            Self::InsufficientThresholdShares => "INSUFFICIENT_THRESHOLD_SHARES",
        }
    }

    /// Canonical `KEY=VALUE` verdict line (`UKI_THRESHOLD_STATUS=...`).
    #[must_use]
    pub const fn status_line(self) -> &'static str {
        match self {
            Self::UnsealedAttested => UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED,
            Self::UnapprovedUkiRejected => "UKI_THRESHOLD_STATUS=UNAPPROVED_UKI_REJECTED",
            Self::InsufficientThresholdShares => "UKI_THRESHOLD_STATUS=INSUFFICIENT_THRESHOLD_SHARES",
        }
    }

    /// Returns `true` iff both UKI attestation and GF(256) threshold unseal succeeded.
    #[must_use]
    pub const fn is_unsealed_attested(self) -> bool {
        matches!(self, Self::UnsealedAttested)
    }
}

impl core::fmt::Display for UkiThresholdStatus {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.status_line())
    }
}

/// Zeroizing unsealed signer key returned only after both UKI attestation and GF(256) threshold
/// KEK reconstruction succeed.
#[derive(Clone, Eq, PartialEq, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct UnsealedSignerKey {
    pub signer_id: alloc::string::String,
    #[zeroize(skip)]
    pub suite: SignerSuite,
    pub key_material: crate::policy::SecretPlaintext,
    pub key_binding_digest: alloc::string::String,
}

impl core::fmt::Debug for UnsealedSignerKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UnsealedSignerKey")
            .field("signer_id", &self.signer_id)
            .field("suite", &self.suite)
            .field("key_material", &"[REDACTED]")
            .field("key_binding_digest", &self.key_binding_digest)
            .finish()
    }
}

/// Successful unseal outcome containing both the auditable receipt and the zeroizing unsealed keys.
#[derive(Debug)]
pub struct SiliconToCommitUnsealOutcome {
    pub status: UkiThresholdStatus,
    pub receipt: SiliconToCommitReceipt,
    pub unsealed_signers: alloc::vec::Vec<UnsealedSignerKey>,
}

/// Fail-closed refusal produced whenever UKI attestation, GF(256) threshold KEK unseal, or signer
/// envelope integrity fails.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SiliconToCommitFailure {
    pub status: UkiThresholdStatus,
    pub reason: alloc::string::String,
    pub uki_denial: Option<crate::uki_attest::UkiAttestationDenial>,
    pub threshold_error: Option<crate::threshold::ThresholdError>,
    pub receipt: alloc::boxed::Box<SiliconToCommitReceipt>,
}

impl core::fmt::Display for SiliconToCommitFailure {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.status.status_line(), self.reason)
    }
}

/// Inputs for [`super::unseal_silicon_to_commit_signers`].
pub struct SiliconToCommitUnsealRequest<'a> {
    pub policy: &'a crate::uki_attest::ApprovedUkiPolicy,
    pub machine_id: &'a str,
    pub uki_generation_id: u64,
    pub measured_uki_blake3: Option<&'a str>,
    pub shares: &'a [crate::threshold::KekShare],
    pub envelopes: &'a [BoundSignerEnvelope],
}
