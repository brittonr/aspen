//! Fail-closed single-use redemption ledger for [`super::ClusterJoinToken`].

use super::*;

/// Recorded single-use redemption receipt stored in [`JoinTokenLedger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinTokenRedemption {
    pub token_id: alloc::string::String,
    pub cluster_id: alloc::string::String,
    pub node_id: alloc::string::String,
    pub role: JoinRole,
    pub nonce_blake3: alloc::string::String,
    pub redeemed_at_epoch: u64,
    pub token_digest_blake3: alloc::string::String,
}

/// Fail-closed single-use redemption ledger for [`ClusterJoinToken`] instances belonging to one
/// cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinTokenLedger {
    cluster_id: alloc::string::String,
    cluster_secret_ref: alloc::string::String,
    redeemed_by_id: alloc::collections::BTreeMap<alloc::string::String, JoinTokenRedemption>,
    redeemed_nonces: alloc::collections::BTreeSet<alloc::string::String>,
}

/// Binding configuration for constructing a [`JoinTokenLedger`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinTokenLedgerConfig<'a> {
    pub cluster_id: &'a str,
    pub cluster_secret_ref: &'a str,
}

impl JoinTokenLedger {
    /// Create a fresh empty ledger bound to `(config.cluster_id, config.cluster_secret_ref)`.
    ///
    /// # Errors
    /// Returns [`crate::denial::KernelError`] if `cluster_id` or `cluster_secret_ref` is
    /// invalid.
    pub fn new(config: JoinTokenLedgerConfig<'_>) -> crate::denial::Result<Self> {
        validate_join_slug(crate::wire::FieldLabel("cluster_id"), config.cluster_id)?;
        check_canonical_ref(config.cluster_secret_ref, crate::wire::FieldLabel("cluster_secret_ref"))?;
        Ok(Self {
            cluster_id: alloc::string::String::from(config.cluster_id),
            cluster_secret_ref: alloc::string::String::from(config.cluster_secret_ref),
            redeemed_by_id: alloc::collections::BTreeMap::new(),
            redeemed_nonces: alloc::collections::BTreeSet::new(),
        })
    }

    /// Cluster identifier this ledger governs.
    #[must_use]
    pub fn cluster_id(&self) -> &str {
        &self.cluster_id
    }

    /// Number of single-use join tokens already redeemed.
    #[must_use]
    pub fn redeemed_count(&self) -> u64 {
        self.redeemed_by_id.len() as u64
    }

    /// True if `token_id` has already been redeemed.
    #[must_use]
    pub fn is_redeemed(&self, token_id: &str) -> bool {
        self.redeemed_by_id.contains_key(token_id)
    }

    /// All recorded redemptions in deterministic `token_id` order.
    #[must_use]
    pub fn redemptions(&self) -> alloc::vec::Vec<JoinTokenRedemption> {
        self.redeemed_by_id.values().cloned().collect()
    }

    /// Redeem `token` for `node_id` at `now_epoch`, failing closed on wrong cluster, tampered
    /// digest, expiry, replay (duplicate `token_id` or `nonce_blake3`), or capacity overflow.
    ///
    /// # Errors
    /// Returns [`crate::denial::KernelError`] on any security check failure without mutating the
    /// ledger.
    pub fn redeem(
        &mut self,
        token: &ClusterJoinToken,
        node_id: &str,
        now_epoch: u64,
    ) -> crate::denial::Result<JoinTokenRedemption> {
        validate_join_slug(crate::wire::FieldLabel("node_id"), node_id)?;
        if token.cluster_id != self.cluster_id {
            return Err(crate::denial::KernelError::Denied("cluster join token belongs to a different cluster"));
        }
        token.verify_integrity(&self.cluster_secret_ref)?;
        if now_epoch >= token.expires_at_epoch {
            return Err(crate::denial::KernelError::Denied("cluster join token has expired"));
        }
        if self.redeemed_by_id.contains_key(&token.token_id) {
            return Err(crate::denial::KernelError::Denied("cluster join token has already been redeemed"));
        }
        if self.redeemed_nonces.contains(&token.nonce_blake3) {
            return Err(crate::denial::KernelError::Denied("cluster join token nonce replay detected"));
        }
        if self.redeemed_by_id.len() >= MAX_REDEEMED_JOIN_TOKENS {
            return Err(crate::denial::KernelError::Denied("cluster join token redemption ledger is full"));
        }

        let receipt = JoinTokenRedemption {
            token_id: token.token_id.clone(),
            cluster_id: token.cluster_id.clone(),
            node_id: alloc::string::String::from(node_id),
            role: token.role,
            nonce_blake3: token.nonce_blake3.clone(),
            redeemed_at_epoch: now_epoch,
            token_digest_blake3: token.digest_blake3.clone(),
        };
        self.redeemed_nonces.insert(token.nonce_blake3.clone());
        self.redeemed_by_id.insert(token.token_id.clone(), receipt.clone());
        debug_assert!(self.redeemed_by_id.len() <= MAX_REDEEMED_JOIN_TOKENS);
        debug_assert!(now_epoch < token.expires_at_epoch);
        Ok(receipt)
    }

    /// Re-hydrate a previously persisted redemption record (for shell restart recovery).
    ///
    /// # Errors
    /// Returns [`crate::denial::KernelError`] on cluster mismatch, malformed record, or replay.
    pub fn record_persisted_redemption(&mut self, redemption: JoinTokenRedemption) -> crate::denial::Result<()> {
        validate_join_slug(crate::wire::FieldLabel("token_id"), &redemption.token_id)?;
        validate_join_slug(crate::wire::FieldLabel("node_id"), &redemption.node_id)?;
        if redemption.cluster_id != self.cluster_id {
            return Err(crate::denial::KernelError::Denied("persisted redemption belongs to a different cluster"));
        }
        check_canonical_ref(&redemption.nonce_blake3, crate::wire::FieldLabel("nonce_blake3"))?;
        check_canonical_ref(&redemption.token_digest_blake3, crate::wire::FieldLabel("token_digest_blake3"))?;
        if self.redeemed_by_id.contains_key(&redemption.token_id)
            || self.redeemed_nonces.contains(&redemption.nonce_blake3)
        {
            return Err(crate::denial::KernelError::Denied("duplicate persisted join token redemption"));
        }
        if self.redeemed_by_id.len() >= MAX_REDEEMED_JOIN_TOKENS {
            return Err(crate::denial::KernelError::Denied("cluster join token redemption ledger is full"));
        }
        self.redeemed_nonces.insert(redemption.nonce_blake3.clone());
        self.redeemed_by_id.insert(redemption.token_id.clone(), redemption);
        debug_assert!(self.redeemed_by_id.len() <= MAX_REDEEMED_JOIN_TOKENS);
        debug_assert_eq!(self.redeemed_nonces.len(), self.redeemed_by_id.len());
        Ok(())
    }
}
