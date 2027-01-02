//! Constant-style GF(256) arithmetic and Lagrange interpolation for Shamir KEK splitting.

const AES_FIELD_REDUCTION_POLY: u8 = 0x1b;

/// Element of the AES finite field `GF(256)` modulo `0x11b`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Gf256(pub(crate) u8);

impl Gf256 {
    #[inline]
    pub(crate) const fn add(self, rhs: Self) -> Self {
        Self(self.0 ^ rhs.0)
    }

    #[inline]
    pub(crate) const fn mul(self, rhs: Self) -> Self {
        let mut a = self.0;
        let mut b = rhs.0;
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
        Self(prod)
    }

    #[inline]
    pub(crate) const fn inv(self) -> Self {
        let a2 = self.mul(self);
        let a3 = a2.mul(self);
        let a6 = a3.mul(a3);
        let a7 = a6.mul(self);
        let a14 = a7.mul(a7);
        let a15 = a14.mul(self);
        let a30 = a15.mul(a15);
        let a31 = a30.mul(self);
        let a62 = a31.mul(a31);
        let a63 = a62.mul(self);
        let a126 = a63.mul(a63);
        let a127 = a126.mul(self);
        a127.mul(a127)
    }

    #[inline]
    pub(crate) const fn div(self, rhs: Self) -> Self {
        self.mul(rhs.inv())
    }
}

/// Evaluate polynomial `coeffs[0] + coeffs[1]*x + ... + coeffs[d]*x^d` in GF(256) via Horner's
/// method.
pub(super) fn eval_polynomial(coeffs: &[u8], x: u8) -> u8 {
    let x = Gf256(x);
    let mut acc = Gf256(0);
    for &coeff in coeffs.iter().rev() {
        acc = acc.mul(x).add(Gf256(coeff));
    }
    acc.0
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
        let mut num = Gf256(1);
        let mut den = Gf256(1);
        for (j, share_j) in quorum.iter().enumerate() {
            if i == j {
                continue;
            }
            let diff = Gf256(share_i.index).add(Gf256(share_j.index));
            if diff.0 == 0 {
                return Err(super::ThresholdError::DuplicateShareIndex(share_i.index));
            }
            num = num.mul(Gf256(target_x).add(Gf256(share_j.index)));
            den = den.mul(diff);
        }
        let coeff = num.div(den).0;
        if let Some(slot) = basis.get_mut(i) {
            *slot = coeff;
        }
    }

    for byte_idx in 0..super::KEK_SHARE_PAYLOAD_BYTES_USIZE {
        let mut acc = Gf256(0);
        for (share, &lagrange_i) in quorum.iter().zip(basis.iter()) {
            let y_i = share.payload.get(byte_idx).copied().unwrap_or(0);
            acc = acc.add(Gf256(y_i).mul(Gf256(lagrange_i)));
        }
        if let Some(slot) = out.get_mut(byte_idx) {
            *slot = acc.0;
        }
    }

    debug_assert!(!quorum.is_empty());
    debug_assert_eq!(basis.len(), quorum.len());
    Ok(out)
}
