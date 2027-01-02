//! Non-constructible hybrid-PQ signature proof witness and verifier port.

use alloc::string::ToString;

use super::*;

/// Wire signature material presented to [`HybridPqSignatureVerifierPort`] for cryptographic
/// verification of both `ML-DSA-87` and stateful `LMS/HSS` signatures over a handshake transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HybridPqSignatureVerifyInput<'a> {
    pub ml_dsa_87_signature: &'a [u8],
    pub lms_hss_signature: &'a [u8],
    pub transcript_ref: &'a str,
    pub bundle_proof_ref: &'a str,
}

/// Verifier port for `ML-DSA-87` peer and stateful `LMS/HSS` root signatures backed by an
/// admitted `.npkg v3` crypto provider.
///
/// Returning `Ok(())` attests that BOTH signatures verified against `input.transcript_ref` and
/// `input.bundle_proof_ref` under `admitted_bundle`. Any failure MUST return
/// [`HybridPqIssue::MlDsa87VerificationFailed`] or [`HybridPqIssue::LmsHssVerificationFailed`].
pub trait HybridPqSignatureVerifierPort {
    fn verify_hybrid_pq_signatures(
        &self,
        admitted_bundle: &VerifiedNpkgV3Bundle,
        input: &HybridPqSignatureVerifyInput<'_>,
    ) -> Result<(), HybridPqIssue>;
}

/// Fail-closed default [`HybridPqSignatureVerifierPort`] denying all signatures until an
/// admitted `.npkg v3` crypto provider is wired.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredHybridPqSignatureVerifier;

impl HybridPqSignatureVerifierPort for UnwiredHybridPqSignatureVerifier {
    fn verify_hybrid_pq_signatures(
        &self,
        _admitted_bundle: &VerifiedNpkgV3Bundle,
        _input: &HybridPqSignatureVerifyInput<'_>,
    ) -> Result<(), HybridPqIssue> {
        Err(HybridPqIssue::MlDsa87VerificationFailed)
    }
}

/// Non-constructible proof witness binding verified `ML-DSA-87` peer and stateful `LMS/HSS` root
/// signature digests, wire lengths, transcript reference, and `.npkg v3` bundle proof reference.
///
/// Minted exclusively by [`verify_hybrid_pq_signatures`] through a
/// [`HybridPqSignatureVerifierPort`]. Callers outside this module cannot forge or deserialize a
/// verified hybrid-PQ signature proof:
///
/// ```compile_fail,E0451
/// use molten_core::fabric_transport::VerifiedHybridPqSignatures;
///
/// let _forged = VerifiedHybridPqSignatures {
///     ml_dsa_87_signature_bytes: 4_627,
///     lms_hss_signature_bytes: 2_048,
///     ml_dsa_87_sig_digest_ref: String::new(),
///     lms_hss_sig_digest_ref: String::new(),
///     transcript_ref: String::new(),
///     bundle_proof_ref: String::new(),
///     _private: (),
/// };
/// ```
///
/// ```compile_fail
/// use molten_core::fabric_transport::VerifiedHybridPqSignatures;
///
/// fn try_parse<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
/// let _ = try_parse::<VerifiedHybridPqSignatures>("forged");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedHybridPqSignatures {
    ml_dsa_87_signature_bytes: u64,
    lms_hss_signature_bytes: u64,
    ml_dsa_87_sig_digest_ref: alloc::string::String,
    lms_hss_sig_digest_ref: alloc::string::String,
    transcript_ref: alloc::string::String,
    bundle_proof_ref: alloc::string::String,
    _private: (),
}

impl VerifiedHybridPqSignatures {
    #[must_use]
    pub const fn ml_dsa_87_signature_bytes(&self) -> u64 {
        self.ml_dsa_87_signature_bytes
    }

    #[must_use]
    pub const fn lms_hss_signature_bytes(&self) -> u64 {
        self.lms_hss_signature_bytes
    }

    #[must_use]
    pub fn ml_dsa_87_sig_digest_ref(&self) -> &str {
        &self.ml_dsa_87_sig_digest_ref
    }

    #[must_use]
    pub fn lms_hss_sig_digest_ref(&self) -> &str {
        &self.lms_hss_sig_digest_ref
    }

    #[must_use]
    pub fn transcript_ref(&self) -> &str {
        &self.transcript_ref
    }

    #[must_use]
    pub fn bundle_proof_ref(&self) -> &str {
        &self.bundle_proof_ref
    }
}

/// Verify `ML-DSA-87` peer and stateful `LMS/HSS` root wire signatures through `verifier` and
/// mint a non-constructible [`VerifiedHybridPqSignatures`] proof witness bound to the exact
/// signature digests, wire lengths, transcript reference, and admitted `.npkg v3` bundle proof.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn verify_hybrid_pq_signatures(
    admitted_bundle: &VerifiedNpkgV3Bundle,
    input: &HybridPqSignatureVerifyInput<'_>,
    verifier: &dyn HybridPqSignatureVerifierPort,
) -> Result<VerifiedHybridPqSignatures, HybridPqIssue> {
    let ml_dsa_len = input.ml_dsa_87_signature.len() as u64;
    if ml_dsa_len != ML_DSA_87_SIGNATURE_BYTES {
        return Err(HybridPqIssue::MalformedMlDsa87Signature);
    }
    let lms_len = input.lms_hss_signature.len() as u64;
    if !(LMS_HSS_MIN_SIGNATURE_BYTES..=LMS_HSS_MAX_SIGNATURE_BYTES).contains(&lms_len) {
        return Err(HybridPqIssue::MalformedLmsHssSignature);
    }
    if !crate::shared::is_canonical_blake3_ref(input.transcript_ref) {
        return Err(HybridPqIssue::TranscriptMismatch);
    }
    if !crate::shared::is_canonical_blake3_ref(input.bundle_proof_ref)
        || input.bundle_proof_ref != admitted_bundle.descriptor().proof_digest_ref
    {
        return Err(HybridPqIssue::BundleProofMismatch);
    }

    verifier.verify_hybrid_pq_signatures(admitted_bundle, input)?;

    let ml_dsa_87_sig_digest_ref = compute_npkg_v3_blake3_ref(input.ml_dsa_87_signature);
    let lms_hss_sig_digest_ref = compute_npkg_v3_blake3_ref(input.lms_hss_signature);
    debug_assert_eq!(ml_dsa_len, ML_DSA_87_SIGNATURE_BYTES);
    debug_assert!(crate::shared::is_canonical_blake3_ref(&ml_dsa_87_sig_digest_ref));
    Ok(VerifiedHybridPqSignatures {
        ml_dsa_87_signature_bytes: ml_dsa_len,
        lms_hss_signature_bytes: lms_len,
        ml_dsa_87_sig_digest_ref,
        lms_hss_sig_digest_ref,
        transcript_ref: input.transcript_ref.to_string(),
        bundle_proof_ref: input.bundle_proof_ref.to_string(),
        _private: (),
    })
}
