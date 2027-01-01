//! Injected randomness port and OS CSPRNG boundary adapter for `aspen-vault`.
//!
//! Production callers use [`OsSecretRng`], which reads cryptographically secure kernel entropy from
//! `/dev/urandom` on Unix hosts and fails closed on non-Unix platforms or short reads. Tests and
//! deterministic simulations may inject [`DeterministicSecretRng`] via the `*_with` helpers.

/// Explicit injected randomness port for vault envelope encryption, KEK splitting, and break-glass
/// challenge generation.
pub trait VaultRng: Send + Sync + std::fmt::Debug {
    /// Fill `dest` completely with random bytes, failing closed if the entropy source is
    /// unavailable.
    ///
    /// # Errors
    /// Returns a diagnostic if the underlying entropy source cannot supply `dest.len()` bytes.
    fn fill_bytes(&self, dest: &mut [u8]) -> core::result::Result<(), String>;
}

/// Single live OS CSPRNG adapter for `aspen-vault` / `molten vault serve`.
///
/// Reads cryptographically secure kernel entropy from `/dev/urandom` on Unix hosts and fails
/// closed on non-Unix targets or I/O errors.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsSecretRng;

impl VaultRng for OsSecretRng {
    fn fill_bytes(&self, dest: &mut [u8]) -> core::result::Result<(), String> {
        #[cfg(unix)]
        {
            use std::io::Read as _;
            let mut file = std::fs::File::open("/dev/urandom")
                .map_err(|err| format!("failed to open OS CSPRNG /dev/urandom: {err}"))?;
            file.read_exact(dest)
                .map_err(|err| format!("failed to read OS CSPRNG bytes from /dev/urandom: {err}"))
        }
        #[cfg(not(unix))]
        {
            let _ = dest;
            Err(String::from("OS CSPRNG entropy requires unix /dev/urandom"))
        }
    }
}

/// Deterministic SplitMix64 stream strictly for unit tests and deterministic simulations.
///
/// NEVER use in production `aspen-vault`; production code uses [`OsSecretRng`].
#[derive(Debug)]
pub struct DeterministicSecretRng {
    state: std::sync::atomic::AtomicU64,
}

impl DeterministicSecretRng {
    /// Construct a deterministic test RNG seeded with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            state: std::sync::atomic::AtomicU64::new(seed),
        }
    }

    fn next_u64(&self) -> u64 {
        let prev = self.state.fetch_add(0x9E37_79B9_7F4A_7C15, std::sync::atomic::Ordering::Relaxed);
        let mut z = prev.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

impl VaultRng for DeterministicSecretRng {
    fn fill_bytes(&self, dest: &mut [u8]) -> core::result::Result<(), String> {
        for chunk in dest.chunks_mut(8) {
            let block = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::VaultRng as _;

    #[test]
    fn os_secret_rng_produces_distinct_non_zero_csprng_bytes() {
        let rng = super::OsSecretRng;
        let mut a = [0_u8; 32];
        let mut b = [0_u8; 32];
        rng.fill_bytes(&mut a).expect("os rng fill a");
        rng.fill_bytes(&mut b).expect("os rng fill b");
        assert_ne!(a, [0_u8; 32]);
        assert_ne!(b, [0_u8; 32]);
        assert_ne!(a, b);
    }

    #[test]
    fn deterministic_secret_rng_is_repeatable_for_identical_seeds() {
        let first = super::DeterministicSecretRng::new(0xA59E_0001);
        let second = super::DeterministicSecretRng::new(0xA59E_0001);
        let mut a = [0_u8; 56];
        let mut b = [0_u8; 56];
        first.fill_bytes(&mut a).expect("det rng a");
        second.fill_bytes(&mut b).expect("det rng b");
        assert_eq!(a, b);
        assert_ne!(a, [0_u8; 56]);
    }
}
