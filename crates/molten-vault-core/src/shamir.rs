//! Pure `#![no_std]` GF(256) Shamir `k`-of-`n` threshold splitting and reconstruction for the
//! 32-byte Aspen Vault Cluster KEK.
//!
//! Field arithmetic uses the AES irreducible polynomial `x^8 + x^4 + x^3 + x + 1` (`0x11b`) with
//! branchless constant-style multiplication and Fermat inversion (`a^254`), zeroizing all
//! intermediate polynomial coefficients and recovered key buffers via [`zeroize::Zeroize`]. Every
//! share embeds `commitment_blake3 = BLAKE3("aspen-vault-kek-commitment-v1" || kek)` so
//! reconstruction fails closed if any share is corrupted, tampered, or mismatched.

/// Schema identifier embedded in serialized [`KekShare`] JSON files.
pub const KEK_SHARE_SCHEMA: &str = "aspen.vault-kek-share.v1";

/// Domain separation prefix for [`compute_kek_commitment`].
pub const KEK_COMMITMENT_DOMAIN: &[u8] = b"aspen-vault-kek-commitment-v1";

/// Minimum quorum threshold `k` for Shamir KEK splitting (`2 <= k <= n`).
pub const MIN_THRESHOLD_K: u8 = 2;

/// Exact byte length of each Shamir KEK share payload (256-bit KEK).
pub const KEK_SHARE_PAYLOAD_BYTES: u64 = crate::crypto::CLUSTER_KEK_BYTES;

const KEK_SHARE_PAYLOAD_BYTES_USIZE: usize = crate::crypto::CLUSTER_KEK_BYTES_USIZE;
const AES_FIELD_REDUCTION_POLY: u8 = 0x1b;

/// Typed error returned by GF(256) Shamir KEK splitting and reconstruction.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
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
    pub payload: [u8; KEK_SHARE_PAYLOAD_BYTES_USIZE],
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
        if self.schema != KEK_SHARE_SCHEMA {
            return Err(ThresholdError::InvalidShare(alloc::format!(
                "unsupported KEK share schema `{}` (expected `{KEK_SHARE_SCHEMA}`)",
                self.schema
            )));
        }
        validate_threshold_params(self.threshold_k, self.total_n)?;
        if self.index == 0 || self.index > self.total_n {
            return Err(ThresholdError::InvalidShare(alloc::format!(
                "share index {} must be in 1..={}",
                self.index,
                self.total_n
            )));
        }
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

/// Split a 32-byte Cluster KEK into `total_n` Shamir shares over GF(256) with reconstruction
/// threshold `threshold_k` (`2 <= threshold_k <= total_n`).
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
    threshold_k: u8,
    total_n: u8,
    entropy: &[u8],
) -> core::result::Result<alloc::vec::Vec<KekShare>, ThresholdError> {
    validate_threshold_params(threshold_k, total_n)?;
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

        for share_pos in 0..n_usize {
            let x = u8::try_from(share_pos.saturating_add(1)).unwrap_or(0);
            let y = eval_polynomial(&coeffs, x);
            if let Some(share_buf) = payloads.get_mut(share_pos)
                && let Some(slot) = share_buf.get_mut(byte_idx)
            {
                *slot = y;
            }
        }
        zeroize::Zeroize::zeroize(coeffs.as_mut_slice());
    }

    let mut shares = alloc::vec::Vec::with_capacity(n_usize);
    for (share_pos, payload) in payloads.iter().enumerate() {
        let index = u8::try_from(share_pos.saturating_add(1)).unwrap_or(0);
        shares.push(KekShare {
            schema: alloc::string::String::from(KEK_SHARE_SCHEMA),
            index,
            threshold_k,
            total_n,
            payload: *payload,
            commitment_blake3,
        });
    }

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
        let idx_slot = seen
            .get_mut(usize::from(share.index))
            .ok_or_else(|| ThresholdError::InvalidShare(alloc::string::String::from("share index out of range")))?;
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

    let recovered = interpolate_at_x(quorum, 0)?;
    let actual_commitment = compute_kek_commitment(&recovered);
    if !crate::identity::encoding::ct_eq_bytes(&actual_commitment, &expected_commitment) {
        return Err(ThresholdError::CommitmentMismatch);
    }

    // Also verify any extra supplied shares beyond `k` against the unique degree < k polynomial
    // defined by `quorum`, so a corrupted extra share cannot pass undetected.
    if let Some(extras) = shares.get(k_usize..) {
        for extra in extras {
            let expected_payload = interpolate_at_x(quorum, extra.index)?;
            if !crate::identity::encoding::ct_eq_bytes(&*expected_payload, &extra.payload) {
                return Err(ThresholdError::CommitmentMismatch);
            }
        }
    }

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

fn validate_threshold_params(threshold_k: u8, total_n: u8) -> core::result::Result<(), ThresholdError> {
    if threshold_k < MIN_THRESHOLD_K {
        return Err(ThresholdError::InvalidParameters(alloc::string::String::from("threshold_k must be >= 2")));
    }
    if total_n < threshold_k {
        return Err(ThresholdError::InvalidParameters(alloc::format!(
            "total_n ({total_n}) must be >= threshold_k ({threshold_k})"
        )));
    }
    Ok(())
}

/// Evaluate polynomial `coeffs[0] + coeffs[1]*x + ... + coeffs[d]*x^d` in GF(256) via Horner's
/// method.
fn eval_polynomial(coeffs: &[u8], x: u8) -> u8 {
    let mut acc = 0_u8;
    for &coeff in coeffs.iter().rev() {
        acc = gf256_add(gf256_mul(acc, x), coeff);
    }
    acc
}

/// Lagrange-interpolate all 32 byte polynomials determined by `quorum` at evaluation point
/// `target_x` in GF(256).
fn interpolate_at_x(
    quorum: &[KekShare],
    target_x: u8,
) -> core::result::Result<zeroize::Zeroizing<[u8; KEK_SHARE_PAYLOAD_BYTES_USIZE]>, ThresholdError> {
    let mut out = zeroize::Zeroizing::new([0_u8; KEK_SHARE_PAYLOAD_BYTES_USIZE]);
    let mut basis = zeroize::Zeroizing::new(alloc::vec![0_u8; quorum.len()]);

    for (i, share_i) in quorum.iter().enumerate() {
        let mut num = 1_u8;
        let mut den = 1_u8;
        for (j, share_j) in quorum.iter().enumerate() {
            if i == j {
                continue;
            }
            let diff = gf256_add(share_i.index, share_j.index);
            if diff == 0 {
                return Err(ThresholdError::DuplicateShareIndex(share_i.index));
            }
            num = gf256_mul(num, gf256_add(target_x, share_j.index));
            den = gf256_mul(den, diff);
        }
        let coeff = gf256_div(num, den);
        if let Some(slot) = basis.get_mut(i) {
            *slot = coeff;
        }
    }

    for byte_idx in 0..KEK_SHARE_PAYLOAD_BYTES_USIZE {
        let mut acc = 0_u8;
        for (share, &lagrange_i) in quorum.iter().zip(basis.iter()) {
            let y_i = share.payload.get(byte_idx).copied().unwrap_or(0);
            acc = gf256_add(acc, gf256_mul(y_i, lagrange_i));
        }
        if let Some(slot) = out.get_mut(byte_idx) {
            *slot = acc;
        }
    }

    Ok(out)
}

/// Addition (and subtraction) in GF(256).
#[inline]
pub(crate) const fn gf256_add(a: u8, b: u8) -> u8 {
    a ^ b
}

/// Branchless constant-style multiplication in GF(256) modulo `0x11b` (AES field).
#[inline]
pub(crate) const fn gf256_mul(mut a: u8, mut b: u8) -> u8 {
    let mut prod = 0_u8;
    let mut bit = 0_u8;
    while bit < 8 {
        let mask = 0_u8.wrapping_sub(b & 1);
        prod ^= a & mask;
        let hi = a & 0x80;
        a <<= 1;
        let reduce = 0_u8.wrapping_sub(hi >> 7);
        a ^= AES_FIELD_REDUCTION_POLY & reduce;
        b >>= 1;
        bit += 1;
    }
    prod
}

/// Branchless multiplicative inverse in GF(256) via Fermat's little theorem (`a^254`).
/// Maps `0 -> 0`.
#[inline]
pub(crate) const fn gf256_inv(a: u8) -> u8 {
    let a2 = gf256_mul(a, a);
    let a3 = gf256_mul(a2, a);
    let a6 = gf256_mul(a3, a3);
    let a7 = gf256_mul(a6, a);
    let a14 = gf256_mul(a7, a7);
    let a15 = gf256_mul(a14, a);
    let a30 = gf256_mul(a15, a15);
    let a31 = gf256_mul(a30, a);
    let a62 = gf256_mul(a31, a31);
    let a63 = gf256_mul(a62, a);
    let a126 = gf256_mul(a63, a63);
    let a127 = gf256_mul(a126, a);
    gf256_mul(a127, a127)
}

/// Division in GF(256) (`a * b^-1`). Caller ensures `b != 0`.
#[inline]
pub(crate) const fn gf256_div(a: u8, b: u8) -> u8 {
    gf256_mul(a, gf256_inv(b))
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
        let decoded = crate::identity::encoding::decode_lower_hex_32(&raw, "KEK share 32-byte hex field")
            .map_err(serde::de::Error::custom);
        zeroize::Zeroize::zeroize(&mut raw);
        decoded
    }
}
