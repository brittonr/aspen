//! Separately provisioned experimental coordination authority; source evidence is not effect
//! authority.
mod attestation;
mod canonical;
mod client;
mod issuance;
mod storage;
#[cfg(test)]
mod tests;

pub use attestation::Challenge;
pub use attestation::ProbeState;
pub use attestation::SignedProbe;
pub use attestation::sign_probe;
pub use attestation::verify_peer_probe;
pub use attestation::verify_probe;
pub use client::SignedInvocation;
pub use client::consume_nonce;
pub use client::require_write_fence;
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
pub use client::sign_request;
pub use client::verify_invocation;
pub use client::verify_request;
pub use issuance::Grant;
pub use issuance::Policy;
pub use issuance::SignedGrant;
pub use issuance::SignedPolicy;
pub use issuance::VerifiedGrant;
pub use issuance::grant_identity;
pub use storage::PUBLIC_PROBE_KEY_SCHEMA;
pub use storage::ProbeKey;
pub use storage::ProbeKeyFile;
pub use storage::ProvisionInput;
pub use storage::PublicProbeKey;
pub use storage::load;
pub use storage::load_at;
pub use storage::load_probe_key;
pub use storage::provision;
pub use storage::wall_clock_ms;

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
