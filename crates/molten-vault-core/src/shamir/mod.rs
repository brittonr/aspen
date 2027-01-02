//! Pure `#![no_std]` GF(256) Shamir `k`-of-`n` threshold splitting and reconstruction for the
//! 32-byte Aspen Vault Cluster KEK.
//!
//! Field arithmetic uses the AES irreducible polynomial `x^8 + x^4 + x^3 + x + 1` (`0x11b`) with
//! branchless constant-style multiplication and Fermat inversion (`a^254`), zeroizing all
//! intermediate polynomial coefficients and recovered key buffers via [`zeroize::Zeroize`]. Every
//! share embeds `commitment_blake3 = BLAKE3("aspen-vault-kek-commitment-v1" || kek)` so
//! reconstruction fails closed if any share is corrupted, tampered, or mismatched.

pub(crate) mod field;
mod types;

pub use types::KekShare;
pub use types::ThresholdError;

/// Schema identifier embedded in serialized [`KekShare`] JSON files.
pub const KEK_SHARE_SCHEMA: &str = "aspen.vault-kek-share.v1";

/// Domain separation prefix for [`compute_kek_commitment`].
pub const KEK_COMMITMENT_DOMAIN: &[u8] = b"aspen-vault-kek-commitment-v1";

/// Minimum quorum threshold `k` for Shamir KEK splitting (`2 <= k <= n`).
pub const MIN_THRESHOLD_K: u8 = 2;

/// Exact byte length of each Shamir KEK share payload (256-bit KEK).
pub const KEK_SHARE_PAYLOAD_BYTES: u64 = crate::crypto::CLUSTER_KEK_BYTES;

pub(super) const KEK_SHARE_PAYLOAD_BYTES_USIZE: usize = crate::crypto::CLUSTER_KEK_BYTES_USIZE;

/// Compute `BLAKE3("aspen-vault-kek-commitment-v1" || kek)` for verifying threshold KEK
/// reconstruction.
#[must_use]
pub fn compute_kek_commitment(kek: &[u8; KEK_SHARE_PAYLOAD_BYTES_USIZE]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(KEK_COMMITMENT_DOMAIN);
    hasher.update(kek);
    *hasher.finalize().as_bytes()
}

/// Exact minimum entropy length (in bytes) required by [`split_kek`] for a given `threshold_k`.
///
/// Each of the 32 KEK bytes requires `threshold_k - 1` random polynomial coefficients in GF(256).
///
/// # Errors
/// Returns [`ThresholdError::InvalidParameters`] if `threshold_k < 2`.
pub fn required_split_entropy_bytes(threshold_k: u8) -> core::result::Result<u64, ThresholdError> {
    if threshold_k < MIN_THRESHOLD_K {
        return Err(ThresholdError::InvalidParameters(alloc::string::String::from("threshold_k must be at least 2")));
    }
    let degree = u64::from(threshold_k.saturating_sub(1));
    Ok(KEK_SHARE_PAYLOAD_BYTES.saturating_mul(degree))
}

/// Shamir `k`-of-`n` split scheme (`2 <= threshold_k <= total_n`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SplitScheme {
    pub threshold_k: u8,
    pub total_n: u8,
}

/// Split a 32-byte Cluster KEK into `scheme.total_n` Shamir shares over GF(256) with reconstruction
/// threshold `scheme.threshold_k` (`2 <= threshold_k <= total_n`).
///
/// Pure and deterministic: the imperative shell supplies CSPRNG coefficient bytes via `entropy`
/// (length `>= 32 * (threshold_k - 1)`). All intermediate polynomial coefficient buffers are
/// zeroized before returning.
///
/// # Errors
/// Returns [`ThresholdError::InvalidParameters`] if `!(2 <= threshold_k <= total_n)`, or
/// [`ThresholdError::InsufficientEntropy`] if `entropy` is too short.
pub fn split_kek(
    kek: &[u8; KEK_SHARE_PAYLOAD_BYTES_USIZE],
    scheme: SplitScheme,
    entropy: &[u8],
) -> core::result::Result<alloc::vec::Vec<KekShare>, ThresholdError> {
    let SplitScheme { threshold_k, total_n } = scheme;
    validate_threshold_params(scheme)?;
    let required_entropy_u64 = required_split_entropy_bytes(threshold_k)?;
    let required_entropy = usize::try_from(required_entropy_u64)
        .map_err(|_| ThresholdError::InvalidParameters(alloc::string::String::from("entropy length overflow")))?;
    if entropy.len() < required_entropy {
        return Err(ThresholdError::InsufficientEntropy {
            required: required_entropy,
            provided: entropy.len(),
        });
    }

    let commitment_blake3 = compute_kek_commitment(kek);
    let degree = usize::from(threshold_k.saturating_sub(1));
    let n_usize = usize::from(total_n);

    let mut payloads = zeroize::Zeroizing::new(alloc::vec![[0_u8; KEK_SHARE_PAYLOAD_BYTES_USIZE]; n_usize]);
    let mut coeffs = zeroize::Zeroizing::new(alloc::vec![0_u8; usize::from(threshold_k)]);

    for (byte_idx, &secret_byte) in kek.iter().enumerate() {
        if let Some(c0) = coeffs.get_mut(0) {
            *c0 = secret_byte;
        }
        let entropy_start = byte_idx.saturating_mul(degree);
        for coeff_idx in 0..degree {
            let src = entropy.get(entropy_start.saturating_add(coeff_idx)).copied().unwrap_or(0);
            if let Some(dst) = coeffs.get_mut(coeff_idx.saturating_add(1)) {
                *dst = src;
            }
        }

        for x in 1..=total_n {
            let share_pos = usize::from(x.saturating_sub(1));
            let y = field::eval_polynomial(&coeffs, x);
            if let Some(share_buf) = payloads.get_mut(share_pos)
                && let Some(slot) = share_buf.get_mut(byte_idx)
            {
                *slot = y;
            }
        }
        zeroize::Zeroize::zeroize(coeffs.as_mut_slice());
    }

    let schema = alloc::string::String::from(KEK_SHARE_SCHEMA);
    let shares: alloc::vec::Vec<KekShare> = (1..=total_n)
        .zip(payloads.iter())
        .map(|(index, payload)| KekShare {
            schema: schema.clone(),
            index,
            threshold_k,
            total_n,
            payload: *payload,
            commitment_blake3,
        })
        .collect();

    debug_assert_eq!(shares.len(), n_usize);
    debug_assert!(shares.iter().all(|s| s.threshold_k == threshold_k && s.total_n == total_n));
    Ok(shares)
}

/// Reconstruct the 32-byte Cluster KEK from `k` or more Shamir shares over GF(256) and
/// cryptographically verify the reconstructed KEK against every share's `commitment_blake3`.
///
/// Fails closed if fewer than `threshold_k` shares are provided, if x-coordinates are zero,
/// out-of-range, or duplicated, if share metadata or commitments conflict, or if any supplied share
/// (including shares beyond the first `threshold_k`) was corrupted or tampered with.
///
/// # Errors
/// Returns [`ThresholdError`] on any structural, quorum, consistency, or commitment failure.
pub fn combine_kek(
    shares: &[KekShare],
) -> core::result::Result<zeroize::Zeroizing<[u8; KEK_SHARE_PAYLOAD_BYTES_USIZE]>, ThresholdError> {
    let Some(first) = shares.first() else {
        return Err(ThresholdError::InsufficientShares {
            required: MIN_THRESHOLD_K,
            provided: 0,
        });
    };
    first.validate()?;
    let threshold_k = first.threshold_k;
    let total_n = first.total_n;
    let expected_commitment = first.commitment_blake3;
    let mut seen = [false; 256];
    for share in shares {
        share.validate()?;
        if share.threshold_k != threshold_k || share.total_n != total_n {
            return Err(ThresholdError::InconsistentShareSet(alloc::string::String::from(
                "shares disagree on (threshold_k, total_n) parameters",
            )));
        }
        if !crate::identity::encoding::ct_eq_bytes(&share.commitment_blake3, &expected_commitment) {
            return Err(ThresholdError::InconsistentShareSet(alloc::string::String::from(
                "shares disagree on commitment_blake3 (shares belong to different KEKs)",
            )));
        }
        let Some(idx_slot) = seen.get_mut(usize::from(share.index)) else {
            return Err(ThresholdError::InvalidShare(alloc::string::String::from("share index out of range")));
        };
        if *idx_slot {
            return Err(ThresholdError::DuplicateShareIndex(share.index));
        }
        *idx_slot = true;
    }
    let k_usize = usize::from(threshold_k);
    if shares.len() < k_usize {
        return Err(ThresholdError::InsufficientShares {
            required: threshold_k,
            provided: shares.len(),
        });
    }
    let quorum = shares.get(..k_usize).ok_or(ThresholdError::InsufficientShares {
        required: threshold_k,
        provided: shares.len(),
    })?;
    let recovered = field::interpolate_at_x(quorum, 0)?;
    let actual_commitment = compute_kek_commitment(&recovered);
    if !crate::identity::encoding::ct_eq_bytes(&actual_commitment, &expected_commitment) {
        return Err(ThresholdError::CommitmentMismatch);
    }
    // Also verify any extra supplied shares beyond `k` against the unique degree < k polynomial
    // defined by `quorum`, so a corrupted extra share cannot pass undetected.
    if let Some(extras) = shares.get(k_usize..) {
        for extra in extras {
            let expected_payload = field::interpolate_at_x(quorum, extra.index)?;
            if !crate::identity::encoding::ct_eq_bytes(&*expected_payload, &extra.payload) {
                return Err(ThresholdError::CommitmentMismatch);
            }
        }
    }
    debug_assert_eq!(quorum.len(), k_usize);
    debug_assert_eq!(actual_commitment, expected_commitment);
    Ok(recovered)
}

/// Reconstruct a [`crate::policy::ClusterKek`] from Shamir shares, additionally enforcing that the
/// recovered KEK is not all-zero.
///
/// # Errors
/// Returns [`ThresholdError`] on any reconstruction, commitment, or all-zero KEK failure.
pub fn combine_cluster_kek(shares: &[KekShare]) -> core::result::Result<crate::policy::ClusterKek, ThresholdError> {
    let recovered = combine_kek(shares)?;
    if recovered.iter().all(|&b| b == 0) {
        return Err(ThresholdError::AllZeroKek);
    }
    Ok(crate::policy::ClusterKek::from_bytes(*recovered))
}

pub(super) fn validate_threshold_params(scheme: SplitScheme) -> core::result::Result<(), ThresholdError> {
    if scheme.threshold_k < MIN_THRESHOLD_K {
        return Err(ThresholdError::InvalidParameters(alloc::string::String::from("threshold_k must be >= 2")));
    }
    if scheme.total_n < scheme.threshold_k {
        return Err(ThresholdError::InvalidParameters(alloc::format!(
            "total_n ({}) must be >= threshold_k ({})",
            scheme.total_n,
            scheme.threshold_k
        )));
    }
    Ok(())
}
