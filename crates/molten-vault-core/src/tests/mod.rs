//! Unit tests for `molten-vault-core`.

mod hardening;
mod records;
mod splits;
mod uki;

pub(super) fn sample_acl(machines: &[&str], units: &[&str]) -> crate::SecretAcl {
    crate::SecretAcl {
        allowed_machines: machines.iter().map(|m| alloc::string::String::from(*m)).collect(),
        allowed_units: units.iter().map(|u| alloc::string::String::from(*u)).collect(),
        max_lease_secs: crate::DEFAULT_LEASE_SECS,
        allow_offline_cache: false,
    }
}

pub(super) fn deterministic_entropy(seed: u8) -> crate::EnvelopeEntropy {
    crate::EnvelopeEntropy {
        dek: [seed.wrapping_add(1); 32],
        nonce: [seed.wrapping_add(2); 12],
        dek_nonce: [seed.wrapping_add(3); 12],
    }
}

pub(super) fn seal_test(
    kek: &crate::ClusterKek,
    id: &crate::SecretId,
    version: u64,
    plaintext: &[u8],
    seed: u8,
) -> crate::EnvelopeCiphertext {
    crate::seal_secret(crate::SealRequest {
        kek,
        id,
        version,
        plaintext,
        now_ms: 1_000,
        entropy: deterministic_entropy(seed),
    })
    .expect("seal")
}
