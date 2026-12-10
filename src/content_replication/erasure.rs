//! Cryptographic-erasure barrier integration for `content_replication`.
//!
//! Binds `retention::erasure_barrier::{EncryptedScopeEnvelope, ErasureBarrierCoordinator}`
//! directly into `content_replication`'s `protected_form` verification and
//! `RetentionPort` pin/cleanup lifecycle so forgotten ciphertext digests are
//! refused fail-closed on sync and unpinned cluster-wide.

use std::collections::BTreeMap;

use molten_core::content_replication::*;

use crate::retention::erasure_barrier::{
    EncryptedScopeEnvelope, ErasureBarrierCoordinator, ProtectedForm,
};

use super::*;

/// Verify `protected_form` and enforce the active cryptographic-erasure barrier
/// against both the transfer envelope and optional `EncryptedScopeEnvelope` metadata.
pub fn verify_protected_form_with_barrier(
    action: &Action,
    envelope: &TransferEnvelope,
    protected_form: &ProtectedForm,
    coordinator: &ErasureBarrierCoordinator,
) -> crate::error::Result<Option<String>> {
    // Always refuse erased ciphertext digests even when protected_form is opaque.
    coordinator.verify_digest_not_erased(&action.content_ref)?;
    coordinator.verify_digest_not_erased(&envelope.content_ref)?;

    match protected_form {
        ProtectedForm::OpaqueProtected => {
            if action.preserve_protected_form && !envelope.protected {
                return Err(crate::error::Failure::invalid_harness(
                    "content-replication protected_form stripped on transfer",
                ));
            }
            Ok(None)
        }
        ProtectedForm::EncryptedScopeEnvelope(scope_env) => {
            if !action.preserve_protected_form || !envelope.protected {
                return Err(crate::error::Failure::invalid_harness(
                    "EncryptedScopeEnvelope requires preserve_protected_form=true and envelope.protected=true",
                ));
            }
            if scope_env.ciphertext_digest != action.content_ref
                || scope_env.ciphertext_digest != envelope.content_ref
            {
                return Err(crate::error::Failure::invalid_harness(
                    "EncryptedScopeEnvelope ciphertext_digest does not match transfer content_ref",
                ));
            }
            coordinator.verify_envelope(scope_env)?;
            let (envelope_ref, _) = scope_env.canonical_preserves()?;
            Ok(Some(envelope_ref))
        }
    }
}

/// RetentionPort wrapper that enforces a live [`ErasureBarrierCoordinator`] on
/// every replication transfer, refusing pins and sync verification for any
/// forgotten ciphertext digest, punctured key slot, or stale generation.
pub struct ErasureGuardedRetentionPort<'a, P: RetentionPort> {
    inner: &'a mut P,
    coordinator: &'a ErasureBarrierCoordinator,
    envelopes: BTreeMap<String, ProtectedForm>,
}

impl<'a, P: RetentionPort> ErasureGuardedRetentionPort<'a, P> {
    /// Wrap `inner` with fail-closed erasure barrier enforcement.
    pub fn new(inner: &'a mut P, coordinator: &'a ErasureBarrierCoordinator) -> Self {
        Self {
            inner,
            coordinator,
            envelopes: BTreeMap::new(),
        }
    }

    /// Register `EncryptedScopeEnvelope` metadata for a ciphertext `content_ref`.
    pub fn register_envelope(&mut self, envelope: EncryptedScopeEnvelope) {
        let digest = envelope.ciphertext_digest.clone();
        self.envelopes
            .insert(digest, ProtectedForm::EncryptedScopeEnvelope(envelope));
    }
}

impl<P: RetentionPort> RetentionPort for ErasureGuardedRetentionPort<'_, P> {
    fn acquire_pin(&mut self, action: &Action) -> crate::error::Result<PinObservation> {
        // Refuse pinning any forgotten ciphertext digest before transfer even begins.
        self.coordinator.verify_digest_not_erased(&action.content_ref)?;
        if let Some(ProtectedForm::EncryptedScopeEnvelope(env)) = self.envelopes.get(&action.content_ref) {
            self.coordinator.verify_envelope(env)?;
        }
        self.inner.acquire_pin(action)
    }

    fn verify_erasure_barrier(
        &mut self,
        action: &Action,
        envelope: &TransferEnvelope,
    ) -> crate::error::Result<Option<String>> {
        let form = self
            .envelopes
            .get(&envelope.content_ref)
            .cloned()
            .unwrap_or(ProtectedForm::OpaqueProtected);
        verify_protected_form_with_barrier(action, envelope, &form, self.coordinator)
    }

    fn authorize_cleanup(&mut self, action: &Action) -> crate::error::Result<CleanupObservation> {
        self.inner.authorize_cleanup(action)
    }
}
