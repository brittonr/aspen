//! Cryptographic-erasure barrier integration for `content_replication`.
//!
//! Binds `retention::erasure_barrier::{EncryptedScopeEnvelope, ErasureBarrierCoordinator}`
//! directly into `content_replication`'s `protected_form` verification and
//! `RetentionPort` pin/cleanup lifecycle so forgotten ciphertext digests are
//! refused fail-closed on sync and unpinned cluster-wide.

use molten_core::content_replication::*;

use super::*;

/// Verify `protected_form` and enforce the active cryptographic-erasure barrier
/// against both the transfer envelope and optional `EncryptedScopeEnvelope` metadata.
pub fn verify_protected_form_with_barrier(
    action: &Action,
    envelope: &TransferEnvelope,
    protected_form: &crate::custody::erasure_barrier::ProtectedForm,
    coordinator: &crate::custody::erasure_barrier::ErasureBarrierCoordinator,
) -> crate::failures::Result<Option<String>> {
    // Always refuse erased ciphertext digests even when protected_form is opaque.
    coordinator.verify_digest_not_erased(&action.content_ref)?;
    coordinator.verify_digest_not_erased(&envelope.content_ref)?;

    match protected_form {
        crate::custody::erasure_barrier::ProtectedForm::OpaqueProtected => {
            if action.preserve_protected_form && !envelope.protected {
                return Err(crate::failures::Failure::invalid_harness(
                    "content-replication protected_form stripped on transfer",
                ));
            }
            debug_assert!(!action.preserve_protected_form || envelope.protected);
            Ok(None)
        }
        crate::custody::erasure_barrier::ProtectedForm::EncryptedScopeEnvelope(scope_env) => {
            if !action.preserve_protected_form || !envelope.protected {
                return Err(crate::failures::Failure::invalid_harness(
                    "EncryptedScopeEnvelope requires preserve_protected_form=true and envelope.protected=true",
                ));
            }
            if scope_env.ciphertext_digest != action.content_ref || scope_env.ciphertext_digest != envelope.content_ref
            {
                return Err(crate::failures::Failure::invalid_harness(
                    "EncryptedScopeEnvelope ciphertext_digest does not match transfer content_ref",
                ));
            }
            coordinator.verify_envelope(scope_env)?;
            let (envelope_ref, _) = scope_env.canonical_preserves()?;
            debug_assert_eq!(scope_env.ciphertext_digest, action.content_ref);
            debug_assert!(!envelope_ref.is_empty());
            Ok(Some(envelope_ref))
        }
    }
}

/// RetentionPort wrapper that enforces a live [`ErasureBarrierCoordinator`] on
/// every replication transfer, refusing pins and sync verification for any
/// forgotten ciphertext digest, punctured key slot, or stale generation.
pub struct BarrierGuardedRetentionPort<'a, P: RetentionPort> {
    inner: &'a mut P,
    coordinator: &'a crate::custody::erasure_barrier::ErasureBarrierCoordinator,
    envelopes: std::collections::BTreeMap<String, crate::custody::erasure_barrier::ProtectedForm>,
}

impl<'a, P: RetentionPort> BarrierGuardedRetentionPort<'a, P> {
    /// Wrap `inner` with fail-closed erasure barrier enforcement.
    pub fn new(inner: &'a mut P, coordinator: &'a crate::custody::erasure_barrier::ErasureBarrierCoordinator) -> Self {
        Self {
            inner,
            coordinator,
            envelopes: std::collections::BTreeMap::new(),
        }
    }

    /// Register `EncryptedScopeEnvelope` metadata for a ciphertext `content_ref`.
    pub fn register_envelope(&mut self, envelope: crate::custody::erasure_barrier::EncryptedScopeEnvelope) {
        let digest = envelope.ciphertext_digest.clone();
        self.envelopes
            .insert(digest, crate::custody::erasure_barrier::ProtectedForm::EncryptedScopeEnvelope(envelope));
    }
}

impl<P: RetentionPort> RetentionPort for BarrierGuardedRetentionPort<'_, P> {
    fn acquire_pin(&mut self, action: &Action) -> crate::failures::Result<PinObservation> {
        // Refuse pinning any forgotten ciphertext digest before transfer even begins.
        self.coordinator.verify_digest_not_erased(&action.content_ref)?;
        if let Some(crate::custody::erasure_barrier::ProtectedForm::EncryptedScopeEnvelope(env)) =
            self.envelopes.get(&action.content_ref)
        {
            self.coordinator.verify_envelope(env)?;
        }
        self.inner.acquire_pin(action)
    }

    fn verify_erasure_barrier(
        &mut self,
        action: &Action,
        envelope: &TransferEnvelope,
    ) -> crate::failures::Result<Option<String>> {
        let form = self
            .envelopes
            .get(&envelope.content_ref)
            .cloned()
            .unwrap_or(crate::custody::erasure_barrier::ProtectedForm::OpaqueProtected);
        verify_protected_form_with_barrier(action, envelope, &form, self.coordinator)
    }

    fn authorize_cleanup(&mut self, action: &Action) -> crate::failures::Result<CleanupObservation> {
        self.inner.authorize_cleanup(action)
    }
}
