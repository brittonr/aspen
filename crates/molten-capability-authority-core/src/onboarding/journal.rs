//! Two-phase durable single-use nonce reservation and consumption ledger for [`JoinToken`].
//!
//! Pure `#![no_std]` + `alloc`: reserves a nonce durably BEFORE credential issuance so concurrent
//! callers and post-restart replays after reservation both fail closed, while keeping Raft voter
//! promotion strictly excluded from join receipts.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

use alloc::collections::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Unforgeable handle returned by [`DurableNonceLedger::reserve_nonce`] and consumed by
/// [`DurableNonceLedger::commit_reserved_nonce`].
///
/// Direct struct-literal construction outside this module fails at compile time:
/// ```compile_fail,E0451
/// use molten_capability_authority_core::onboarding::DurableNonceReservation;
/// let _ = DurableNonceReservation {
///     nonce_blake3: String::new(),
///     token_id: String::new(),
///     node_id: String::new(),
///     token_digest_blake3: String::new(),
/// };
/// ```
// r[verify molten.peer_bootstrap.single_step_cluster_join]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableNonceReservation {
    nonce_blake3: String,
    token_id: String,
    node_id: String,
    token_digest_blake3: String,
}

impl DurableNonceReservation {
    #[must_use]
    pub fn nonce_blake3(&self) -> &str {
        &self.nonce_blake3
    }

    #[must_use]
    pub fn token_id(&self) -> &str {
        &self.token_id
    }

    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.node_id
    }
}

/// Fail-closed durable single-use nonce ledger for bound [`JoinToken`] cluster joins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableNonceLedger {
    audience: String,
    target_endpoint: String,
    wire_domain: String,
    cluster_secret_ref: String,
    by_nonce: BTreeMap<String, DurableNonceRecord>,
    by_token_id: BTreeMap<String, String>,
}

impl DurableNonceLedger {
    /// Construct a fresh ledger bound to `(audience, target_endpoint, wire_domain,
    /// cluster_secret_ref)`.
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial`] if any configuration field is invalid.
    pub fn new(config: &DurableNonceLedgerConfig<'_>) -> core::result::Result<Self, JoinTokenDenial> {
        codec::validate_bound_slug(config.audience, crate::wire::FieldLabel("invalid audience"))?;
        codec::validate_target_endpoint(config.target_endpoint)?;
        codec::validate_wire_domain(config.wire_domain)?;
        codec::validate_canonical_join_ref(config.cluster_secret_ref, crate::wire::FieldLabel("cluster_secret_ref"))?;
        Ok(Self {
            audience: String::from(config.audience),
            target_endpoint: String::from(config.target_endpoint),
            wire_domain: String::from(config.wire_domain),
            cluster_secret_ref: String::from(config.cluster_secret_ref),
            by_nonce: BTreeMap::new(),
            by_token_id: BTreeMap::new(),
        })
    }

    #[must_use]
    pub fn audience(&self) -> &str {
        &self.audience
    }

    #[must_use]
    pub fn target_endpoint(&self) -> &str {
        &self.target_endpoint
    }

    #[must_use]
    pub fn wire_domain(&self) -> &str {
        &self.wire_domain
    }

    #[must_use]
    pub fn entry_count(&self) -> u64 {
        self.by_nonce.len() as u64
    }

    #[must_use]
    pub fn nonce_disposition(&self, nonce_blake3: &str) -> Option<NonceDisposition> {
        self.by_nonce.get(nonce_blake3).map(|record| record.disposition)
    }

    #[must_use]
    pub fn records(&self) -> Vec<DurableNonceRecord> {
        self.by_nonce.values().cloned().collect()
    }

    /// Phase 1: verify all bindings and durably reserve `token`'s nonce before credential issuance.
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial`] fail-closed without mutating the ledger on any binding failure,
    /// expiry, concurrent reservation collision, replay, or capacity exhaustion.
    pub fn reserve_nonce(
        &mut self,
        token: &JoinToken,
        request: &JoinRedemptionRequest<'_>,
    ) -> core::result::Result<(DurableNonceReservation, DurableNonceRecord), JoinTokenDenial> {
        codec::validate_bound_slug(request.node_id, crate::wire::FieldLabel("invalid node_id"))?;
        token.verify_binding(&BoundJoinVerificationContext {
            expected_audience: &self.audience,
            expected_target_endpoint: &self.target_endpoint,
            expected_config_epoch: request.expected_config_epoch,
            expected_wire_domain: &self.wire_domain,
            cluster_secret_ref: &self.cluster_secret_ref,
            now_epoch: request.now_epoch,
        })?;

        if let Some(existing) = self.by_nonce.get(&token.nonce_blake3) {
            return match existing.disposition {
                NonceDisposition::Reserved => Err(JoinTokenDenial::NonceAlreadyReserved),
                NonceDisposition::Consumed => Err(JoinTokenDenial::NonceReplay),
            };
        }
        if self.by_token_id.contains_key(&token.token_id) {
            return Err(JoinTokenDenial::TokenIdReplay);
        }
        if self.by_nonce.len() >= MAX_NONCE_LEDGER_ENTRIES {
            return Err(JoinTokenDenial::LedgerFull);
        }

        let record = DurableNonceRecord {
            nonce_blake3: token.nonce_blake3.clone(),
            token_id: token.token_id.clone(),
            audience: token.audience.clone(),
            node_id: String::from(request.node_id),
            role: token.role,
            config_epoch: token.config_epoch,
            reserved_at_epoch: request.now_epoch,
            consumed_at_epoch: None,
            token_digest_blake3: token.digest_blake3.clone(),
            disposition: NonceDisposition::Reserved,
        };
        let reservation = DurableNonceReservation {
            nonce_blake3: token.nonce_blake3.clone(),
            token_id: token.token_id.clone(),
            node_id: String::from(request.node_id),
            token_digest_blake3: token.digest_blake3.clone(),
        };
        self.by_token_id.insert(token.token_id.clone(), token.nonce_blake3.clone());
        self.by_nonce.insert(token.nonce_blake3.clone(), record.clone());
        debug_assert!(self.by_nonce.len() <= MAX_NONCE_LEDGER_ENTRIES);
        debug_assert_eq!(self.by_token_id.len(), self.by_nonce.len());
        Ok((reservation, record))
    }

    /// Phase 2: transition an active [`DurableNonceReservation`] from `Reserved` to `Consumed` and
    /// emit a non-voting [`JoinAdmissionReceipt`].
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial`] if the reservation does not match an active `Reserved` record.
    pub fn commit_reserved_nonce(
        &mut self,
        reservation: DurableNonceReservation,
        committed_at_epoch: u64,
    ) -> core::result::Result<(JoinAdmissionReceipt, DurableNonceRecord), JoinTokenDenial> {
        let Some(entry) = self.by_nonce.get_mut(&reservation.nonce_blake3) else {
            return Err(JoinTokenDenial::ReservationMismatch);
        };
        match entry.disposition {
            NonceDisposition::Consumed => return Err(JoinTokenDenial::NonceReplay),
            NonceDisposition::Reserved => {}
        }
        if entry.token_id != reservation.token_id
            || entry.node_id != reservation.node_id
            || entry.token_digest_blake3 != reservation.token_digest_blake3
        {
            return Err(JoinTokenDenial::ReservationMismatch);
        }
        if committed_at_epoch < entry.reserved_at_epoch {
            return Err(JoinTokenDenial::InvalidField("committed_at_epoch precedes reserved_at_epoch"));
        }

        entry.disposition = NonceDisposition::Consumed;
        entry.consumed_at_epoch = Some(committed_at_epoch);
        let updated_record = entry.clone();
        debug_assert_eq!(updated_record.disposition, NonceDisposition::Consumed);
        debug_assert!(committed_at_epoch >= updated_record.reserved_at_epoch);
        let receipt = JoinAdmissionReceipt {
            token_id: updated_record.token_id.clone(),
            audience: updated_record.audience.clone(),
            target_endpoint: self.target_endpoint.clone(),
            node_id: updated_record.node_id.clone(),
            admitted_role: updated_record.role,
            config_epoch: updated_record.config_epoch,
            nonce_blake3: updated_record.nonce_blake3.clone(),
            token_digest_blake3: updated_record.token_digest_blake3.clone(),
            committed_at_epoch,
            is_voter_promotion_admitted: false,
        };
        Ok((receipt, updated_record))
    }

    /// Rehydrate a previously persisted `Reserved` or `Consumed` record after restart so neither
    /// in-flight reservations nor consumed nonces can ever be replayed.
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial`] on audience mismatch, malformed fields, duplicates, or capacity
    /// exhaustion.
    pub fn rehydrate_persisted_record(
        &mut self,
        record: DurableNonceRecord,
    ) -> core::result::Result<(), JoinTokenDenial> {
        codec::validate_bound_slug(&record.token_id, crate::wire::FieldLabel("invalid token_id"))?;
        codec::validate_bound_slug(&record.node_id, crate::wire::FieldLabel("invalid node_id"))?;
        codec::validate_canonical_join_ref(&record.nonce_blake3, crate::wire::FieldLabel("nonce_blake3"))?;
        codec::validate_canonical_join_ref(
            &record.token_digest_blake3,
            crate::wire::FieldLabel("token_digest_blake3"),
        )?;
        if record.audience != self.audience {
            return Err(JoinTokenDenial::AudienceMismatch);
        }
        if record.config_epoch == 0 {
            return Err(JoinTokenDenial::InvalidField("config_epoch must be > 0"));
        }
        if self.by_nonce.contains_key(&record.nonce_blake3) {
            return Err(JoinTokenDenial::NonceReplay);
        }
        if self.by_token_id.contains_key(&record.token_id) {
            return Err(JoinTokenDenial::TokenIdReplay);
        }
        if self.by_nonce.len() >= MAX_NONCE_LEDGER_ENTRIES {
            return Err(JoinTokenDenial::LedgerFull);
        }
        self.by_token_id.insert(record.token_id.clone(), record.nonce_blake3.clone());
        self.by_nonce.insert(record.nonce_blake3.clone(), record);
        debug_assert!(self.by_nonce.len() <= MAX_NONCE_LEDGER_ENTRIES);
        debug_assert_eq!(self.by_token_id.len(), self.by_nonce.len());
        Ok(())
    }
}
