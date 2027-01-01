//! Protocol-agnostic request dispatcher for the native Aspen Vault Authority.

mod admin;
mod fetch;
mod payload;
mod put;

pub use payload::SecretFetchRequest;
pub use put::SecretWriteMode;

/// Core Aspen Vault Authority request handler shared between HTTP (`/v1/secrets/*`) and Iroh ALPN
/// `/onix/secrets/1`.
#[derive(Clone)]
#[derive(Debug)]
pub struct SecretAuthorityService {
    store: std::sync::Arc<crate::ledger::SecretStore>,
    default_actor: String,
    uki_policy: std::sync::Arc<molten_vault_core::ApprovedUkiPolicy>,
    clock: std::sync::Arc<dyn crate::VaultClock>,
}

impl SecretAuthorityService {
    /// Wrap a durable [`crate::ledger::SecretStore`] into a request-dispatching
    /// authority service backed by [`crate::SystemAuthorityClock`] for live Unix-epoch token
    /// expiry.
    ///
    /// Tests and deterministic simulations may override the clock via [`Self::with_clock`].
    #[must_use]
    pub fn new(store: std::sync::Arc<crate::ledger::SecretStore>) -> Self {
        Self {
            store,
            default_actor: String::from("aspen-vault-operator"),
            uki_policy: std::sync::Arc::new(molten_vault_core::ApprovedUkiPolicy::new(
                molten_vault_core::AttestationEnforcement::Permissive,
            )),
            clock: std::sync::Arc::new(crate::SystemAuthorityClock),
        }
    }

    /// Attach an explicit [`crate::VaultClock`] capability port to this authority service.
    #[must_use]
    pub fn with_clock(mut self, clock: std::sync::Arc<dyn crate::VaultClock>) -> Self {
        self.clock = clock;
        self
    }

    /// Read the current timestamp in milliseconds from the injected [`crate::VaultClock`].
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    /// Attach a validated measured-UKI attestation policy to this authority service.
    #[must_use]
    pub fn with_uki_policy(mut self, uki_policy: molten_vault_core::ApprovedUkiPolicy) -> Self {
        self.uki_policy = std::sync::Arc::new(uki_policy);
        self
    }

    /// Borrow the active measured-UKI attestation policy.
    #[must_use]
    pub fn uki_policy(&self) -> &molten_vault_core::ApprovedUkiPolicy {
        &self.uki_policy
    }

    /// Borrow the underlying durable store.
    #[must_use]
    pub fn store(&self) -> &crate::ledger::SecretStore {
        &self.store
    }
}
