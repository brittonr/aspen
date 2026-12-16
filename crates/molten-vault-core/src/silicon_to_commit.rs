//! Silicon-to-Commit hardware-rooted UKI + GF(256) Shamir `k`-of-`n` KEK unseal binding for
//! Mantle Ed25519 quorum, Noble LMS/HSS, and Lattice UCAN signing keys.
//!
//! Pure `#![no_std]` functional core:
//! 1. Verifies `measured_uki_blake3` against an [`crate::uki_attest::ApprovedUkiPolicy`]
//!    (matching OnixOS `UkiGeneration.uki_blake3`). Missing, malformed, unenrolled, or unapproved
//!    UKI hashes fail closed with [`UkiThresholdStatus::UnapprovedUkiRejected`].
//! 2. Reconstructs the 32-byte Cluster KEK via [`crate::threshold::combine_cluster_kek`] over
//!    GF(256). Fewer than `k` valid Shamir shares, duplicate indices, or commitment mismatches
//!    fail closed with [`UkiThresholdStatus::InsufficientThresholdShares`].
//! 3. Unseals envelope-encrypted Mantle Ed25519 quorum, Noble LMS/HSS, and Lattice UCAN signer
//!    key envelopes via [`crate::crypto::open_secret`], verifies each signer's BLAKE3 key
//!    commitment, and emits a canonical [`SiliconToCommitReceipt`] carrying
//!    `UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED` with zero plaintext retention.

/// Canonical schema identifier for [`SiliconToCommitReceipt`].
pub const SILICON_TO_COMMIT_RECEIPT_SCHEMA: &str = "aspen.silicon-to-commit-unseal.v1";

/// Environment / verdict key emitted by Wave 9 UKI + threshold unseal gates.
pub const UKI_THRESHOLD_STATUS_ENV_KEY: &str = "UKI_THRESHOLD_STATUS";

/// Canonical passing status line required by Kiln and Wave 9 Lattice DAG gates.
pub const UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED: &str = "UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED";

/// Domain-separation prefix for bound signer key commitments.
pub const SIGNER_KEY_COMMITMENT_DOMAIN: &[u8] = b"aspen-silicon-to-commit-signer-key-v1";

/// Domain-separation prefix for per-signer unseal binding digests.
pub const SIGNER_BINDING_DOMAIN: &[u8] = b"aspen-silicon-to-commit-signer-binding-v1";

/// Domain-separation prefix for [`SiliconToCommitReceipt`] digests.
pub const UNSEAL_RECEIPT_DOMAIN: &[u8] = b"aspen-silicon-to-commit-receipt-v1";

/// Maximum number of bound signer envelopes admitted in one unseal request.
pub const MAX_BOUND_SIGNERS: usize = 64;

/// Maximum byte length for UCAN DID / capability scope metadata fields.
pub const MAX_SIGNER_META_BYTES: usize = 256;

/// Fail-closed hardware-rooted UKI + GF(256) threshold unseal verdict.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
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

/// Cryptographic signer suite bound to the hardware-rooted Aspen Vault KEK.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "suite", rename_all = "snake_case")]
pub enum SignerSuite {
    /// Mantle VCS Ed25519 builder/quorum signing key.
    MantleEd25519Quorum {
        quorum_threshold: u8,
        quorum_total: u8,
    },
    /// Noble post-quantum stateful hash-based LMS/HSS signing key.
    NobleLmsHss {
        tree_height: u8,
        winternitz_w: u8,
    },
    /// Lattice UCAN capability delegation signing key.
    LatticeUcan {
        audience_did: alloc::string::String,
        capability_scope: alloc::string::String,
    },
}

impl SignerSuite {
    /// Stable machine-readable suite label.
    #[must_use]
    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::MantleEd25519Quorum { .. } => "mantle_ed25519_quorum",
            Self::NobleLmsHss { .. } => "noble_lms_hss",
            Self::LatticeUcan { .. } => "lattice_ucan",
        }
    }

    /// Validate suite parameters fail-closed.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on invalid quorum, LMS/HSS, or UCAN
    /// metadata bounds.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        match self {
            Self::MantleEd25519Quorum {
                quorum_threshold,
                quorum_total,
            } => {
                if *quorum_threshold == 0 || *quorum_total < *quorum_threshold {
                    return Err(crate::identity::SecretError::validation(
                        "mantle_ed25519_quorum requires 1 <= quorum_threshold <= quorum_total",
                    ));
                }
                Ok(())
            }
            Self::NobleLmsHss {
                tree_height,
                winternitz_w,
            } => {
                if *tree_height == 0 || *tree_height > 25 {
                    return Err(crate::identity::SecretError::validation(
                        "noble_lms_hss tree_height must be in 1..=25",
                    ));
                }
                if !matches!(*winternitz_w, 1 | 2 | 4 | 8) {
                    return Err(crate::identity::SecretError::validation(
                        "noble_lms_hss winternitz_w must be one of 1, 2, 4, or 8",
                    ));
                }
                Ok(())
            }
            Self::LatticeUcan {
                audience_did,
                capability_scope,
            } => {
                validate_meta_field("lattice_ucan.audience_did", audience_did)?;
                validate_meta_field("lattice_ucan.capability_scope", capability_scope)?;
                Ok(())
            }
        }
    }
}

/// Envelope-encrypted signer key bound to the Aspen Vault Cluster KEK.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundSignerEnvelope {
    pub signer_id: alloc::string::String,
    pub suite: SignerSuite,
    pub secret_id: crate::identity::SecretId,
    pub version: u64,
    pub sealed_key_material: crate::policy::EnvelopeCiphertext,
    pub key_commitment_hex: alloc::string::String,
}

impl BoundSignerEnvelope {
    /// Validate structural invariants of this bound signer envelope.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if any field is malformed.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        crate::identity::validate_slug("bound_signer.signer_id", &self.signer_id)?;
        self.suite.validate()?;
        self.secret_id.validate()?;
        if self.version == 0 {
            return Err(crate::identity::SecretError::validation("bound signer version must be >= 1"));
        }
        let _decoded = crate::identity::encoding::decode_lower_hex_32(
            &self.key_commitment_hex,
            "bound signer key commitment",
        )?;
        Ok(())
    }
}

/// Inputs for sealing a signer key into a [`BoundSignerEnvelope`].
pub struct SealBoundSignerInput<'a> {
    pub kek: &'a crate::policy::ClusterKek,
    pub signer_id: &'a str,
    pub suite: SignerSuite,
    pub secret_id: crate::identity::SecretId,
    pub version: u64,
    pub key_material: &'a [u8],
    pub now_ms: u64,
    pub entropy: crate::crypto::EnvelopeEntropy,
}

/// Compute `BLAKE3(SIGNER_KEY_COMMITMENT_DOMAIN || signer_id || suite_kind || key_material)`.
#[must_use]
pub fn compute_signer_key_commitment_hex(
    signer_id: &str,
    suite: &SignerSuite,
    key_material: &[u8],
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(SIGNER_KEY_COMMITMENT_DOMAIN);
    update_len_prefixed(&mut hasher, signer_id.as_bytes());
    update_len_prefixed(&mut hasher, suite.kind_label().as_bytes());
    update_len_prefixed(&mut hasher, key_material);
    let digest = *hasher.finalize().as_bytes();
    crate::identity::encoding::encode_lower_hex(&digest)
}

/// Seal a Mantle Ed25519 quorum, Noble LMS/HSS, or Lattice UCAN signing key under `ClusterKek`.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on validation or envelope encryption failure.
pub fn seal_bound_signer(
    input: SealBoundSignerInput<'_>,
) -> core::result::Result<BoundSignerEnvelope, crate::identity::SecretError> {
    crate::identity::validate_slug("bound_signer.signer_id", input.signer_id)?;
    input.suite.validate()?;
    input.secret_id.validate()?;
    if input.version == 0 {
        return Err(crate::identity::SecretError::validation("bound signer version must be >= 1"));
    }
    if input.key_material.is_empty() {
        return Err(crate::identity::SecretError::validation("bound signer key material must not be empty"));
    }
    let sealed_key_material = crate::crypto::seal_secret(crate::crypto::SealRequest {
        kek: input.kek,
        id: &input.secret_id,
        version: input.version,
        plaintext: input.key_material,
        now_ms: input.now_ms,
        entropy: input.entropy,
    })?;
    let key_commitment_hex = compute_signer_key_commitment_hex(input.signer_id, &input.suite, input.key_material);
    Ok(BoundSignerEnvelope {
        signer_id: alloc::string::String::from(input.signer_id),
        suite: input.suite,
        secret_id: input.secret_id,
        version: input.version,
        sealed_key_material,
        key_commitment_hex,
    })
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

/// Non-sensitive binding entry embedded in [`SiliconToCommitReceipt`].
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignerBindingReceipt {
    pub signer_id: alloc::string::String,
    pub suite_kind: alloc::string::String,
    pub key_commitment_hex: alloc::string::String,
    pub key_binding_digest: alloc::string::String,
}

/// Plaintext-free canonical receipt binding measured UKI, GF(256) threshold quorum, and unsealed
/// signer identities.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiliconToCommitReceipt {
    pub schema: alloc::string::String,
    pub status: UkiThresholdStatus,
    pub status_line: alloc::string::String,
    pub machine_id: alloc::string::String,
    pub uki_generation_id: u64,
    pub measured_uki_blake3: Option<alloc::string::String>,
    pub threshold_k: u8,
    pub shares_presented: usize,
    pub kek_commitment_hex: Option<alloc::string::String>,
    pub signer_bindings: alloc::vec::Vec<SignerBindingReceipt>,
    pub receipt_digest: alloc::string::String,
}

impl SiliconToCommitReceipt {
    /// Returns `true` iff this receipt represents a full `UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED`
    /// outcome covering Mantle Ed25519 quorum, Noble LMS/HSS, and Lattice UCAN signers.
    #[must_use]
    pub fn has_complete_signer_triad(&self) -> bool {
        let has_mantle = self
            .signer_bindings
            .iter()
            .any(|b| b.suite_kind == "mantle_ed25519_quorum");
        let has_noble = self.signer_bindings.iter().any(|b| b.suite_kind == "noble_lms_hss");
        let has_ucan = self.signer_bindings.iter().any(|b| b.suite_kind == "lattice_ucan");
        self.status.is_unsealed_attested() && has_mantle && has_noble && has_ucan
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

/// Inputs for [`unseal_silicon_to_commit_signers`].
pub struct SiliconToCommitUnsealRequest<'a> {
    pub policy: &'a crate::uki_attest::ApprovedUkiPolicy,
    pub machine_id: &'a str,
    pub uki_generation_id: u64,
    pub measured_uki_blake3: Option<&'a str>,
    pub shares: &'a [crate::threshold::KekShare],
    pub envelopes: &'a [BoundSignerEnvelope],
}

/// Fail-closed Silicon-to-Commit unseal gate:
/// 1. Requires `measured_uki_blake3` to match an approved UKI digest for `machine_id` (even if
///    `policy.require_uki_attestation` is `false`, unenrolled machines fail closed here).
/// 2. Requires `>= k` valid GF(256) Shamir shares reconstructing the verified Cluster KEK.
/// 3. Unseals and verifies all bound signer envelopes (`MantleEd25519Quorum`, `NobleLmsHss`,
///    `LatticeUcan`) and returns `UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED`.
///
/// # Errors
/// Returns [`SiliconToCommitFailure`] with `UkiThresholdStatus::UnapprovedUkiRejected` or
/// `UkiThresholdStatus::InsufficientThresholdShares` and a zero-plaintext audit receipt on any
/// failure.
pub fn unseal_silicon_to_commit_signers(
    request: &SiliconToCommitUnsealRequest<'_>,
) -> core::result::Result<SiliconToCommitUnsealOutcome, SiliconToCommitFailure> {
    let observed_k = request
        .shares
        .first()
        .map_or(crate::threshold::MIN_THRESHOLD_K, |share| share.threshold_k);

    // Gate 1: Measured UKI attestation MUST explicitly pass (`Verified`). `NotRequired` fails closed.
    let verified_uki = match request.policy.verify(request.machine_id, request.measured_uki_blake3) {
        Ok(crate::uki_attest::UkiAttestationOutcome::Verified { measured_uki_blake3 }) => measured_uki_blake3,
        Ok(crate::uki_attest::UkiAttestationOutcome::NotRequired) => {
            let denial = crate::uki_attest::UkiAttestationDenial::NoApprovedUkiForMachine {
                machine: alloc::string::String::from(request.machine_id),
            };
            let receipt = build_receipt(ReceiptBuildInput {
                status: UkiThresholdStatus::UnapprovedUkiRejected,
                machine_id: request.machine_id,
                uki_generation_id: request.uki_generation_id,
                measured_uki_blake3: request.measured_uki_blake3.map(alloc::string::String::from),
                threshold_k: observed_k,
                shares_presented: request.shares.len(),
                kek_commitment_hex: None,
                signer_bindings: alloc::vec::Vec::new(),
            });
            return Err(SiliconToCommitFailure {
                status: UkiThresholdStatus::UnapprovedUkiRejected,
                reason: alloc::format!("silicon-to-commit requires enrolled UKI approval: {denial}"),
                uki_denial: Some(denial),
                threshold_error: None,
                receipt: alloc::boxed::Box::new(receipt),
            });
        }
        Err(denial) => {
            let receipt = build_receipt(ReceiptBuildInput {
                status: UkiThresholdStatus::UnapprovedUkiRejected,
                machine_id: request.machine_id,
                uki_generation_id: request.uki_generation_id,
                measured_uki_blake3: request.measured_uki_blake3.map(alloc::string::String::from),
                threshold_k: observed_k,
                shares_presented: request.shares.len(),
                kek_commitment_hex: None,
                signer_bindings: alloc::vec::Vec::new(),
            });
            return Err(SiliconToCommitFailure {
                status: UkiThresholdStatus::UnapprovedUkiRejected,
                reason: alloc::format!("measured UKI rejected: {denial}"),
                uki_denial: Some(denial),
                threshold_error: None,
                receipt: alloc::boxed::Box::new(receipt),
            });
        }
    };

    // Gate 2: GF(256) k-of-n Shamir KEK reconstruction MUST succeed and match commitment.
    let cluster_kek = match crate::threshold::combine_cluster_kek(request.shares) {
        Ok(kek) => kek,
        Err(threshold_err) => {
            let receipt = build_receipt(ReceiptBuildInput {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                machine_id: request.machine_id,
                uki_generation_id: request.uki_generation_id,
                measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
                threshold_k: observed_k,
                shares_presented: request.shares.len(),
                kek_commitment_hex: None,
                signer_bindings: alloc::vec::Vec::new(),
            });
            return Err(SiliconToCommitFailure {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                reason: alloc::format!("GF(256) threshold KEK unseal failed: {threshold_err}"),
                uki_denial: None,
                threshold_error: Some(threshold_err),
                receipt: alloc::boxed::Box::new(receipt),
            });
        }
    };

    let kek_commitment = crate::threshold::compute_kek_commitment(cluster_kek.as_bytes());
    let kek_commitment_hex = crate::identity::encoding::encode_lower_hex(&kek_commitment);

    // Gate 3: Validate and unseal all bound signer envelopes.
    if request.envelopes.is_empty() || request.envelopes.len() > MAX_BOUND_SIGNERS {
        let receipt = build_receipt(ReceiptBuildInput {
            status: UkiThresholdStatus::InsufficientThresholdShares,
            machine_id: request.machine_id,
            uki_generation_id: request.uki_generation_id,
            measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
            threshold_k: observed_k,
            shares_presented: request.shares.len(),
            kek_commitment_hex: Some(kek_commitment_hex),
            signer_bindings: alloc::vec::Vec::new(),
        });
        return Err(SiliconToCommitFailure {
            status: UkiThresholdStatus::InsufficientThresholdShares,
            reason: alloc::format!(
                "bound signer envelope count {} must be in 1..={MAX_BOUND_SIGNERS}",
                request.envelopes.len()
            ),
            uki_denial: None,
            threshold_error: None,
            receipt: alloc::boxed::Box::new(receipt),
        });
    }

    let mut seen_ids = alloc::collections::BTreeSet::new();
    let mut unsealed_signers = alloc::vec::Vec::with_capacity(request.envelopes.len());
    let mut signer_bindings = alloc::vec::Vec::with_capacity(request.envelopes.len());

    for envelope in request.envelopes {
        if let Err(err) = envelope.validate() {
            let receipt = build_receipt(ReceiptBuildInput {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                machine_id: request.machine_id,
                uki_generation_id: request.uki_generation_id,
                measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
                threshold_k: observed_k,
                shares_presented: request.shares.len(),
                kek_commitment_hex: Some(kek_commitment_hex),
                signer_bindings: alloc::vec::Vec::new(),
            });
            return Err(SiliconToCommitFailure {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                reason: alloc::format!("invalid signer envelope `{}`: {err}", envelope.signer_id),
                uki_denial: None,
                threshold_error: None,
                receipt: alloc::boxed::Box::new(receipt),
            });
        }
        if !seen_ids.insert(envelope.signer_id.as_str()) {
            let receipt = build_receipt(ReceiptBuildInput {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                machine_id: request.machine_id,
                uki_generation_id: request.uki_generation_id,
                measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
                threshold_k: observed_k,
                shares_presented: request.shares.len(),
                kek_commitment_hex: Some(kek_commitment_hex),
                signer_bindings: alloc::vec::Vec::new(),
            });
            return Err(SiliconToCommitFailure {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                reason: alloc::format!("duplicate bound signer_id `{}`", envelope.signer_id),
                uki_denial: None,
                threshold_error: None,
                receipt: alloc::boxed::Box::new(receipt),
            });
        }
        let plaintext = match crate::crypto::open_secret(
            &cluster_kek,
            &envelope.secret_id,
            &envelope.sealed_key_material,
        ) {
            Ok(pt) => pt,
            Err(err) => {
                let receipt = build_receipt(ReceiptBuildInput {
                    status: UkiThresholdStatus::InsufficientThresholdShares,
                    machine_id: request.machine_id,
                    uki_generation_id: request.uki_generation_id,
                    measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
                    threshold_k: observed_k,
                    shares_presented: request.shares.len(),
                    kek_commitment_hex: Some(kek_commitment_hex),
                    signer_bindings: alloc::vec::Vec::new(),
                });
                return Err(SiliconToCommitFailure {
                    status: UkiThresholdStatus::InsufficientThresholdShares,
                    reason: alloc::format!("failed to open signer `{}` with threshold KEK: {err}", envelope.signer_id),
                    uki_denial: None,
                    threshold_error: None,
                    receipt: alloc::boxed::Box::new(receipt),
                });
            }
        };

        let recomputed_commitment =
            compute_signer_key_commitment_hex(&envelope.signer_id, &envelope.suite, plaintext.as_bytes());
        if !crate::identity::encoding::ct_eq_str(&recomputed_commitment, &envelope.key_commitment_hex) {
            let receipt = build_receipt(ReceiptBuildInput {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                machine_id: request.machine_id,
                uki_generation_id: request.uki_generation_id,
                measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
                threshold_k: observed_k,
                shares_presented: request.shares.len(),
                kek_commitment_hex: Some(kek_commitment_hex),
                signer_bindings: alloc::vec::Vec::new(),
            });
            return Err(SiliconToCommitFailure {
                status: UkiThresholdStatus::InsufficientThresholdShares,
                reason: alloc::format!(
                    "signer `{}` key commitment mismatch after KEK unseal",
                    envelope.signer_id
                ),
                uki_denial: None,
                threshold_error: None,
                receipt: alloc::boxed::Box::new(receipt),
            });
        }

        let key_binding_digest = compute_signer_binding_digest(
            verified_uki.as_str(),
            &kek_commitment_hex,
            &envelope.signer_id,
            &envelope.suite,
            &envelope.key_commitment_hex,
        );

        signer_bindings.push(SignerBindingReceipt {
            signer_id: envelope.signer_id.clone(),
            suite_kind: alloc::string::String::from(envelope.suite.kind_label()),
            key_commitment_hex: envelope.key_commitment_hex.clone(),
            key_binding_digest: key_binding_digest.clone(),
        });
        unsealed_signers.push(UnsealedSignerKey {
            signer_id: envelope.signer_id.clone(),
            suite: envelope.suite.clone(),
            key_material: plaintext,
            key_binding_digest,
        });
    }

    let receipt = build_receipt(ReceiptBuildInput {
        status: UkiThresholdStatus::UnsealedAttested,
        machine_id: request.machine_id,
        uki_generation_id: request.uki_generation_id,
        measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
        threshold_k: observed_k,
        shares_presented: request.shares.len(),
        kek_commitment_hex: Some(kek_commitment_hex),
        signer_bindings,
    });

    Ok(SiliconToCommitUnsealOutcome {
        status: UkiThresholdStatus::UnsealedAttested,
        receipt,
        unsealed_signers,
    })
}

/// Fail-closed verification of a serialized [`SiliconToCommitReceipt`].
///
/// # Errors
/// Returns [`crate::identity::SecretError::Validation`] if schema, status line, digest fields, or
/// `receipt_digest` do not match canonical recomputation.
pub fn verify_silicon_to_commit_receipt(
    receipt: &SiliconToCommitReceipt,
) -> core::result::Result<(), crate::identity::SecretError> {
    if receipt.schema != SILICON_TO_COMMIT_RECEIPT_SCHEMA {
        return Err(crate::identity::SecretError::validation("unsupported silicon-to-commit receipt schema"));
    }
    if receipt.status_line != receipt.status.status_line() {
        return Err(crate::identity::SecretError::validation(
            "silicon-to-commit status_line disagrees with status enum",
        ));
    }
    crate::identity::validate_slug("receipt.machine_id", &receipt.machine_id)?;
    let _digest = crate::identity::encoding::decode_lower_hex_32(&receipt.receipt_digest, "receipt_digest")?;
    if receipt.status.is_unsealed_attested() {
        let Some(ref uki) = receipt.measured_uki_blake3 else {
            return Err(crate::identity::SecretError::validation(
                "UNSEALED_ATTESTED receipt must carry measured_uki_blake3",
            ));
        };
        let _uki = crate::identity::encoding::decode_lower_hex_32(uki, "measured_uki_blake3")?;
        let Some(ref kek_hex) = receipt.kek_commitment_hex else {
            return Err(crate::identity::SecretError::validation(
                "UNSEALED_ATTESTED receipt must carry kek_commitment_hex",
            ));
        };
        let _kek = crate::identity::encoding::decode_lower_hex_32(kek_hex, "kek_commitment_hex")?;
        if receipt.threshold_k < crate::threshold::MIN_THRESHOLD_K
            || receipt.shares_presented < usize::from(receipt.threshold_k)
        {
            return Err(crate::identity::SecretError::validation(
                "UNSEALED_ATTESTED receipt must satisfy shares_presented >= threshold_k >= 2",
            ));
        }
    }
    let recomputed = compute_receipt_digest(receipt);
    if !crate::identity::encoding::ct_eq_str(&recomputed, &receipt.receipt_digest) {
        return Err(crate::identity::SecretError::validation(
            "silicon-to-commit receipt_digest verification failed",
        ));
    }
    Ok(())
}

struct ReceiptBuildInput<'a> {
    status: UkiThresholdStatus,
    machine_id: &'a str,
    uki_generation_id: u64,
    measured_uki_blake3: Option<alloc::string::String>,
    threshold_k: u8,
    shares_presented: usize,
    kek_commitment_hex: Option<alloc::string::String>,
    signer_bindings: alloc::vec::Vec<SignerBindingReceipt>,
}

fn build_receipt(input: ReceiptBuildInput<'_>) -> SiliconToCommitReceipt {
    let mut receipt = SiliconToCommitReceipt {
        schema: alloc::string::String::from(SILICON_TO_COMMIT_RECEIPT_SCHEMA),
        status: input.status,
        status_line: alloc::string::String::from(input.status.status_line()),
        machine_id: alloc::string::String::from(input.machine_id),
        uki_generation_id: input.uki_generation_id,
        measured_uki_blake3: input.measured_uki_blake3,
        threshold_k: input.threshold_k,
        shares_presented: input.shares_presented,
        kek_commitment_hex: input.kek_commitment_hex,
        signer_bindings: input.signer_bindings,
        receipt_digest: alloc::string::String::new(),
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    receipt
}

fn compute_signer_binding_digest(
    uki_blake3: &str,
    kek_commitment_hex: &str,
    signer_id: &str,
    suite: &SignerSuite,
    key_commitment_hex: &str,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(SIGNER_BINDING_DOMAIN);
    update_len_prefixed(&mut hasher, uki_blake3.as_bytes());
    update_len_prefixed(&mut hasher, kek_commitment_hex.as_bytes());
    update_len_prefixed(&mut hasher, signer_id.as_bytes());
    update_len_prefixed(&mut hasher, suite.kind_label().as_bytes());
    update_len_prefixed(&mut hasher, key_commitment_hex.as_bytes());
    let digest = *hasher.finalize().as_bytes();
    crate::identity::encoding::encode_lower_hex(&digest)
}

fn compute_receipt_digest(receipt: &SiliconToCommitReceipt) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(UNSEAL_RECEIPT_DOMAIN);
    update_len_prefixed(&mut hasher, receipt.schema.as_bytes());
    update_len_prefixed(&mut hasher, receipt.status.as_str().as_bytes());
    update_len_prefixed(&mut hasher, receipt.status_line.as_bytes());
    update_len_prefixed(&mut hasher, receipt.machine_id.as_bytes());
    hasher.update(&receipt.uki_generation_id.to_le_bytes());
    match &receipt.measured_uki_blake3 {
        Some(uki) => {
            hasher.update(&[1]);
            update_len_prefixed(&mut hasher, uki.as_bytes());
        }
        None => {
            hasher.update(&[0]);
        }
    }
    hasher.update(&[receipt.threshold_k]);
    let shares_u64 = u64::try_from(receipt.shares_presented).unwrap_or(u64::MAX);
    hasher.update(&shares_u64.to_le_bytes());
    match &receipt.kek_commitment_hex {
        Some(kek) => {
            hasher.update(&[1]);
            update_len_prefixed(&mut hasher, kek.as_bytes());
        }
        None => {
            hasher.update(&[0]);
        }
    }
    let binding_count = u64::try_from(receipt.signer_bindings.len()).unwrap_or(u64::MAX);
    hasher.update(&binding_count.to_le_bytes());
    for binding in &receipt.signer_bindings {
        update_len_prefixed(&mut hasher, binding.signer_id.as_bytes());
        update_len_prefixed(&mut hasher, binding.suite_kind.as_bytes());
        update_len_prefixed(&mut hasher, binding.key_commitment_hex.as_bytes());
        update_len_prefixed(&mut hasher, binding.key_binding_digest.as_bytes());
    }
    let digest = *hasher.finalize().as_bytes();
    crate::identity::encoding::encode_lower_hex(&digest)
}

fn update_len_prefixed(hasher: &mut blake3::Hasher, data: &[u8]) {
    let len = u64::try_from(data.len()).unwrap_or(u64::MAX);
    hasher.update(&len.to_le_bytes());
    hasher.update(data);
}

fn validate_meta_field(field: &str, value: &str) -> core::result::Result<(), crate::identity::SecretError> {
    if value.is_empty()
        || value.len() > MAX_SIGNER_META_BYTES
        || !value.is_ascii()
        || value.trim() != value
        || value.bytes().any(|b| b.is_ascii_control())
    {
        return Err(crate::identity::SecretError::validation(alloc::format!(
            "{field} must be non-empty bounded trimmed ASCII"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deterministic_entropy(seed: u8) -> crate::crypto::EnvelopeEntropy {
        crate::crypto::EnvelopeEntropy {
            dek: [seed.wrapping_add(11); 32],
            nonce: [seed.wrapping_add(22); 12],
            dek_nonce: [seed.wrapping_add(33); 12],
        }
    }

    fn uki_digest(label: &str) -> crate::uki_attest::ApprovedUkiHash {
        let digest = blake3::hash(label.as_bytes());
        let hex = crate::identity::encoding::encode_lower_hex(digest.as_bytes());
        crate::uki_attest::ApprovedUkiHash::parse(&hex).expect("valid approved uki hash")
    }

    fn sample_triad_envelopes(kek: &crate::policy::ClusterKek) -> alloc::vec::Vec<BoundSignerEnvelope> {
        let mantle = seal_bound_signer(SealBoundSignerInput {
            kek,
            signer_id: "mantle-quorum-builder",
            suite: SignerSuite::MantleEd25519Quorum {
                quorum_threshold: 2,
                quorum_total: 3,
            },
            secret_id: crate::identity::SecretId::parse("machine:aspen3/mantle/ed25519").expect("id"),
            version: 1,
            key_material: b"mantle-ed25519-quorum-seed-bytes-01",
            now_ms: 1_700_000_000_000,
            entropy: deterministic_entropy(1),
        })
        .expect("seal mantle");

        let noble = seal_bound_signer(SealBoundSignerInput {
            kek,
            signer_id: "noble-lms-hss-root",
            suite: SignerSuite::NobleLmsHss {
                tree_height: 10,
                winternitz_w: 4,
            },
            secret_id: crate::identity::SecretId::parse("machine:aspen3/noble/lms-hss").expect("id"),
            version: 1,
            key_material: b"noble-lms-hss-stateful-seed-bytes-02",
            now_ms: 1_700_000_000_000,
            entropy: deterministic_entropy(2),
        })
        .expect("seal noble");

        let ucan = seal_bound_signer(SealBoundSignerInput {
            kek,
            signer_id: "lattice-ucan-authority",
            suite: SignerSuite::LatticeUcan {
                audience_did: alloc::string::String::from("did:key:z6MkAspen3WorldAuthority"),
                capability_scope: alloc::string::String::from("aspen/world/promote"),
            },
            secret_id: crate::identity::SecretId::parse("machine:aspen3/lattice/ucan").expect("id"),
            version: 1,
            key_material: b"lattice-ucan-signing-key-bytes-03",
            now_ms: 1_700_000_000_000,
            entropy: deterministic_entropy(3),
        })
        .expect("seal ucan");

        alloc::vec![mantle, noble, ucan]
    }

    // r[verify aspen.w9.uki_threshold_vault]
    #[test]
    fn approved_uki_and_k_of_n_shares_unseal_mantle_noble_ucan_signers() {
        let kek_bytes = [0x5a_u8; 32];
        let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
        let split_entropy = [0x3c_u8; 64]; // 32 * (3 - 1) = 64 for 3-of-5
        let shares = crate::threshold::split_kek(&kek_bytes, 3, 5, &split_entropy).expect("3-of-5 split");

        let approved_uki = uki_digest("onixos-aspen3-uki-gen-42");
        let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(true);
        policy
            .approve_machine_uki("aspen3", approved_uki.clone())
            .expect("approve uki");

        let envelopes = sample_triad_envelopes(&kek);
        let quorum_shares = alloc::vec![shares[0].clone(), shares[2].clone(), shares[4].clone()];

        let outcome = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
            policy: &policy,
            machine_id: "aspen3",
            uki_generation_id: 42,
            measured_uki_blake3: Some(approved_uki.as_str()),
            shares: &quorum_shares,
            envelopes: &envelopes,
        })
        .expect("approved UKI + 3-of-5 shares must unseal");

        assert_eq!(outcome.status, UkiThresholdStatus::UnsealedAttested);
        assert_eq!(outcome.receipt.status_line, UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
        assert!(outcome.receipt.has_complete_signer_triad());
        assert_eq!(outcome.unsealed_signers.len(), 3);
        assert_eq!(
            outcome.unsealed_signers[0].key_material.as_bytes(),
            b"mantle-ed25519-quorum-seed-bytes-01"
        );
        assert_eq!(
            outcome.unsealed_signers[1].key_material.as_bytes(),
            b"noble-lms-hss-stateful-seed-bytes-02"
        );
        assert_eq!(
            outcome.unsealed_signers[2].key_material.as_bytes(),
            b"lattice-ucan-signing-key-bytes-03"
        );

        // Debug redacts key material.
        let dbg = alloc::format!("{:?}", outcome.unsealed_signers[0]);
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains("mantle-ed25519-quorum-seed"));

        // Receipt verifies and roundtrips cleanly through JSON.
        verify_silicon_to_commit_receipt(&outcome.receipt).expect("valid receipt");
        let json = serde_json::to_string(&outcome.receipt).expect("serialize receipt");
        assert!(!json.contains("mantle-ed25519-quorum-seed"));
        let decoded: SiliconToCommitReceipt = serde_json::from_str(&json).expect("deserialize receipt");
        assert_eq!(decoded, outcome.receipt);
        verify_silicon_to_commit_receipt(&decoded).expect("decoded receipt verifies");
    }

    // r[verify aspen.w9.uki_threshold_vault]
    #[test]
    fn unapproved_uki_hash_fails_closed_even_with_valid_threshold_shares() {
        let kek_bytes = [0x77_u8; 32];
        let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
        let split_entropy = [0x19_u8; 32]; // 2-of-3
        let shares = crate::threshold::split_kek(&kek_bytes, 2, 3, &split_entropy).expect("2-of-3 split");

        let approved_uki = uki_digest("onixos-aspen3-uki-approved");
        let rogue_uki = uki_digest("onixos-aspen3-uki-tampered-kernel");
        let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(true);
        policy
            .approve_machine_uki("aspen3", approved_uki)
            .expect("approve uki");

        let envelopes = sample_triad_envelopes(&kek);

        let err = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
            policy: &policy,
            machine_id: "aspen3",
            uki_generation_id: 99,
            measured_uki_blake3: Some(rogue_uki.as_str()),
            shares: &shares[..2],
            envelopes: &envelopes,
        })
        .expect_err("unapproved UKI hash must fail closed");

        assert_eq!(err.status, UkiThresholdStatus::UnapprovedUkiRejected);
        assert_eq!(err.receipt.status, UkiThresholdStatus::UnapprovedUkiRejected);
        assert_ne!(err.receipt.status_line, UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
        assert!(err.receipt.signer_bindings.is_empty());
        assert!(matches!(
            err.uki_denial,
            Some(crate::uki_attest::UkiAttestationDenial::UnapprovedUkiHash { .. })
        ));
        verify_silicon_to_commit_receipt(&err.receipt).expect("failure receipt is signed & valid");

        // Also fail closed when policy has require_uki_attestation=false and machine is unenrolled.
        let permissive_policy = crate::uki_attest::ApprovedUkiPolicy::new(false);
        let unenrolled_err = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
            policy: &permissive_policy,
            machine_id: "rogue-host",
            uki_generation_id: 1,
            measured_uki_blake3: Some(rogue_uki.as_str()),
            shares: &shares[..2],
            envelopes: &envelopes,
        })
        .expect_err("unenrolled machine must fail closed");
        assert_eq!(unenrolled_err.status, UkiThresholdStatus::UnapprovedUkiRejected);
    }

    // r[verify aspen.w9.uki_threshold_vault]
    #[test]
    fn fewer_than_k_shamir_shares_fails_closed_even_with_approved_uki() {
        let kek_bytes = [0x88_u8; 32];
        let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
        let split_entropy = [0x44_u8; 64]; // 3-of-5
        let shares = crate::threshold::split_kek(&kek_bytes, 3, 5, &split_entropy).expect("3-of-5 split");

        let approved_uki = uki_digest("onixos-aspen3-uki-approved");
        let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(true);
        policy
            .approve_machine_uki("aspen3", approved_uki.clone())
            .expect("approve uki");
        let envelopes = sample_triad_envelopes(&kek);

        // Only 2 shares presented when k = 3: MUST fail closed!
        let err_two = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
            policy: &policy,
            machine_id: "aspen3",
            uki_generation_id: 7,
            measured_uki_blake3: Some(approved_uki.as_str()),
            shares: &shares[..2],
            envelopes: &envelopes,
        })
        .expect_err("< k shares must fail closed");

        assert_eq!(err_two.status, UkiThresholdStatus::InsufficientThresholdShares);
        assert_eq!(err_two.receipt.status, UkiThresholdStatus::InsufficientThresholdShares);
        assert_ne!(err_two.receipt.status_line, UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
        assert!(matches!(
            err_two.threshold_error,
            Some(crate::threshold::ThresholdError::InsufficientShares {
                required: 3,
                provided: 2
            })
        ));
        assert!(err_two.receipt.signer_bindings.is_empty());

        // Zero shares also fails closed.
        let err_zero = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
            policy: &policy,
            machine_id: "aspen3",
            uki_generation_id: 7,
            measured_uki_blake3: Some(approved_uki.as_str()),
            shares: &[],
            envelopes: &envelopes,
        })
        .expect_err("0 shares must fail closed");
        assert_eq!(err_zero.status, UkiThresholdStatus::InsufficientThresholdShares);
    }

    #[test]
    fn tampered_share_and_tampered_receipt_fail_closed() {
        let kek_bytes = [0xab_u8; 32];
        let kek = crate::policy::ClusterKek::from_bytes(kek_bytes);
        let split_entropy = [0x21_u8; 32];
        let mut shares = crate::threshold::split_kek(&kek_bytes, 2, 3, &split_entropy).expect("2-of-3 split");

        let approved_uki = uki_digest("onixos-aspen3-uki-gen-10");
        let mut policy = crate::uki_attest::ApprovedUkiPolicy::new(true);
        policy
            .approve_machine_uki("aspen3", approved_uki.clone())
            .expect("approve uki");
        let envelopes = sample_triad_envelopes(&kek);

        // Corrupt a share byte.
        shares[1].payload[0] ^= 0x01;
        let err = unseal_silicon_to_commit_signers(&SiliconToCommitUnsealRequest {
            policy: &policy,
            machine_id: "aspen3",
            uki_generation_id: 10,
            measured_uki_blake3: Some(approved_uki.as_str()),
            shares: &shares[..2],
            envelopes: &envelopes,
        })
        .expect_err("corrupted share must fail closed");
        assert_eq!(err.status, UkiThresholdStatus::InsufficientThresholdShares);
        assert!(matches!(
            err.threshold_error,
            Some(crate::threshold::ThresholdError::CommitmentMismatch)
        ));

        // Tampering with receipt digest fails verification.
        let mut tampered_receipt = *err.receipt;
        tampered_receipt.status = UkiThresholdStatus::UnsealedAttested;
        tampered_receipt.status_line = alloc::string::String::from(UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED);
        assert!(verify_silicon_to_commit_receipt(&tampered_receipt).is_err());
    }
}
