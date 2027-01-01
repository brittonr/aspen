//! Constant-style GF(256) arithmetic and Lagrange interpolation for Shamir KEK splitting.

const AES_FIELD_REDUCTION_POLY: u8 = 0x1b;

/// Evaluate polynomial `coeffs[0] + coeffs[1]*x + ... + coeffs[d]*x^d` in GF(256) via Horner's
/// method.
pub(super) fn eval_polynomial(coeffs: &[u8], x: u8) -> u8 {
    let mut acc = 0_u8;
    for &coeff in coeffs.iter().rev() {
        acc = gf256_add(gf256_mul(acc, x), coeff);
    }
    acc
}

/// Lagrange-interpolate all 32 byte polynomials determined by `quorum` at evaluation point
/// `target_x` in GF(256).
pub(super) fn interpolate_at_x(
    quorum: &[super::KekShare],
    target_x: u8,
) -> core::result::Result<zeroize::Zeroizing<[u8; super::KEK_SHARE_PAYLOAD_BYTES_USIZE]>, super::ThresholdError> {
    let mut out = zeroize::Zeroizing::new([0_u8; super::KEK_SHARE_PAYLOAD_BYTES_USIZE]);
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
                return Err(super::ThresholdError::DuplicateShareIndex(share_i.index));
            }
            num = gf256_mul(num, gf256_add(target_x, share_j.index));
            den = gf256_mul(den, diff);
        }
        let coeff = gf256_div(num, den);
        if let Some(slot) = basis.get_mut(i) {
            *slot = coeff;
        }
    }

    for byte_idx in 0..super::KEK_SHARE_PAYLOAD_BYTES_USIZE {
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
        bit = bit.saturating_add(1);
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
