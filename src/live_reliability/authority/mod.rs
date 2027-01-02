//! Separately provisioned experimental coordination authority; source evidence is not effect
//! authority.
mod attestation;
mod canonical;
mod client;
mod issuance;
mod storage;
#[cfg(test)]
mod tests;

mod attestation_facade {
    pub use super::attestation::Challenge;
    pub use super::attestation::ProbeState;
    pub use super::attestation::SignedProbe;
    pub use super::attestation::sign_probe;
    pub use super::attestation::verify_peer_probe;
    pub use super::attestation::verify_probe;
}

mod client_facade {
    pub use super::client::SignedInvocation;
    pub use super::client::consume_nonce;
    pub use super::client::require_write_fence;
    pub use super::client::sign_request;
    pub use super::client::verify_invocation;
    pub use super::client::verify_request;
}

mod issuance_facade {
    pub use super::issuance::Grant;
    pub use super::issuance::Policy;
    pub use super::issuance::SignedGrant;
    pub use super::issuance::SignedPolicy;
    pub use super::issuance::VerifiedGrant;
    pub use super::issuance::grant_identity;
}

mod storage_facade {
    pub use super::storage::PUBLIC_PROBE_KEY_SCHEMA;
    pub use super::storage::ProbeKey;
    pub use super::storage::ProbeKeyFile;
    pub use super::storage::ProvisionInput;
    pub use super::storage::PublicProbeKey;
    pub use super::storage::load;
    pub use super::storage::load_at;
    pub use super::storage::load_probe_key;
    pub use super::storage::provision;
    pub use super::storage::wall_clock_ms;
}

pub use self::attestation_facade::*;
pub use self::client_facade::*;
pub use self::issuance_facade::*;
pub use self::storage_facade::*;

/// Signs `unsigned_request` for `client_scope_ref` with `key`, without a grant, as test fixtures
/// do.
#[cfg(test)]
pub(crate) fn sign_invocation<T: serde::Serialize>(
    key: &iroh::SecretKey,
    client_scope_ref: &str,
    unsigned_request: &T,
    nonce: [u8; 32],
    fence_term: u64,
) -> crate::failures::Result<SignedInvocation> {
    client::sign_invocation(key, client_scope_ref, unsigned_request, nonce, fence_term)
}

fn denied(message: impl Into<String>) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}

#[cfg(test)]
pub(crate) fn signed_probe_fixture(key: &iroh::SecretKey, challenge: Challenge, state: ProbeState) -> SignedProbe {
    let signature = canonical::sign("live-readiness-probe", &(&challenge, &state), key).expect("test probe signing");
    SignedProbe {
        challenge,
        state,
        signature,
    }
}
