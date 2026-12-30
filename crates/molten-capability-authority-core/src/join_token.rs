//! Single-use, cluster-bound `ClusterJoinToken` and deterministic redemption ledger.
//!
//! Pure `#![no_std]` + `alloc`: rejects expired, replayed (by token ID or nonce), tampered, or
//! wrong-cluster join tokens fail-closed.

pub use crate::onboarding::*;

/// Domain separation context for computing [`ClusterJoinToken::digest_blake3`].
pub const CLUSTER_JOIN_TOKEN_DOMAIN: &str = "aspen.authority.cluster-join-token.v1";
/// Maximum number of redeemed join tokens tracked in a [`JoinTokenLedger`].
pub const MAX_REDEEMED_JOIN_TOKENS: usize = 16_384;
/// Maximum byte length of `token_id`, `cluster_id`, or `node_id`.
pub const MAX_JOIN_IDENTIFIER_BYTES: usize = 128;

/// Cluster membership role granted upon redeeming a [`ClusterJoinToken`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum JoinRole {
    Voter,
    Learner,
    Witness,
    Worker,
}

impl JoinRole {
    /// Canonical lowercase role label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Voter => "voter",
            Self::Learner => "learner",
            Self::Witness => "witness",
            Self::Worker => "worker",
        }
    }

    /// Parse a canonical role string (`voter`, `learner`, `witness`, `worker`).
    ///
    /// # Errors
    /// Returns [`crate::denial::AuthorityError::Denied`] for any unknown role.
    pub fn parse(raw: &str) -> crate::denial::Result<Self> {
        match raw {
            "voter" => Ok(Self::Voter),
            "learner" => Ok(Self::Learner),
            "witness" => Ok(Self::Witness),
            "worker" => Ok(Self::Worker),
            _ => Err(crate::denial::AuthorityError::Denied("unsupported cluster join role")),
        }
    }
}

/// Parameters for issuing a fresh [`ClusterJoinToken`].
pub struct JoinTokenIssueInput<'a> {
    pub token_id: &'a str,
    pub cluster_id: &'a str,
    pub role: JoinRole,
    pub expires_at_epoch: u64,
    pub nonce_blake3: &'a str,
    pub issuer_ref: &'a str,
    pub cluster_secret_ref: &'a str,
}

/// Single-use, tamper-evident cluster join token bound to one cluster ID, role, nonce, and expiry
/// epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterJoinToken {
    pub token_id: alloc::string::String,
    pub cluster_id: alloc::string::String,
    pub role: JoinRole,
    pub expires_at_epoch: u64,
    pub nonce_blake3: alloc::string::String,
    pub issuer_ref: alloc::string::String,
    pub digest_blake3: alloc::string::String,
}

impl ClusterJoinToken {
    /// Construct a validated, integrity-bound [`ClusterJoinToken`].
    ///
    /// # Errors
    /// Returns [`crate::denial::AuthorityError`] if any identifier, ref, or expiry bound is
    /// invalid.
    pub fn issue(input: &JoinTokenIssueInput<'_>) -> crate::denial::Result<Self> {
        validate_join_slug("token_id", input.token_id)?;
        validate_join_slug("cluster_id", input.cluster_id)?;
        if input.expires_at_epoch == 0 {
            return Err(crate::denial::AuthorityError::Denied("join token expires_at_epoch must be > 0"));
        }
        check_canonical_ref(input.nonce_blake3, "nonce_blake3")?;
        check_canonical_ref(input.issuer_ref, "issuer_ref")?;
        check_canonical_ref(input.cluster_secret_ref, "cluster_secret_ref")?;

        let digest_blake3 = compute_join_token_digest(input);
        Ok(Self {
            token_id: alloc::string::String::from(input.token_id),
            cluster_id: alloc::string::String::from(input.cluster_id),
            role: input.role,
            expires_at_epoch: input.expires_at_epoch,
            nonce_blake3: alloc::string::String::from(input.nonce_blake3),
            issuer_ref: alloc::string::String::from(input.issuer_ref),
            digest_blake3,
        })
    }

    /// Recompute and constant-time-verify [`Self::digest_blake3`] against `cluster_secret_ref`.
    ///
    /// # Errors
    /// Returns [`crate::denial::AuthorityError`] on malformed fields or digest mismatch
    /// (tampering).
    pub fn verify_integrity(&self, cluster_secret_ref: &str) -> crate::denial::Result<()> {
        validate_join_slug("token_id", &self.token_id)?;
        validate_join_slug("cluster_id", &self.cluster_id)?;
        if self.expires_at_epoch == 0 {
            return Err(crate::denial::AuthorityError::Denied("join token expires_at_epoch must be > 0"));
        }
        check_canonical_ref(&self.nonce_blake3, "nonce_blake3")?;
        check_canonical_ref(&self.issuer_ref, "issuer_ref")?;
        check_canonical_ref(&self.digest_blake3, "digest_blake3")?;
        check_canonical_ref(cluster_secret_ref, "cluster_secret_ref")?;

        let expected = compute_join_token_digest(&JoinTokenIssueInput {
            token_id: &self.token_id,
            cluster_id: &self.cluster_id,
            role: self.role,
            expires_at_epoch: self.expires_at_epoch,
            nonce_blake3: &self.nonce_blake3,
            issuer_ref: &self.issuer_ref,
            cluster_secret_ref,
        });
        if !ct_eq_str(&self.digest_blake3, &expected) {
            return Err(crate::denial::AuthorityError::Denied("cluster join token digest verification failed"));
        }
        Ok(())
    }
}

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

impl JoinTokenLedger {
    /// Create a fresh empty ledger bound to `(cluster_id, cluster_secret_ref)`.
    ///
    /// # Errors
    /// Returns [`crate::denial::AuthorityError`] if `cluster_id` or `cluster_secret_ref` is
    /// invalid.
    pub fn new(cluster_id: &str, cluster_secret_ref: &str) -> crate::denial::Result<Self> {
        validate_join_slug("cluster_id", cluster_id)?;
        check_canonical_ref(cluster_secret_ref, "cluster_secret_ref")?;
        Ok(Self {
            cluster_id: alloc::string::String::from(cluster_id),
            cluster_secret_ref: alloc::string::String::from(cluster_secret_ref),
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
    /// Returns [`crate::denial::AuthorityError`] on any security check failure without mutating the
    /// ledger.
    pub fn redeem(
        &mut self,
        token: &ClusterJoinToken,
        node_id: &str,
        now_epoch: u64,
    ) -> crate::denial::Result<JoinTokenRedemption> {
        validate_join_slug("node_id", node_id)?;
        if token.cluster_id != self.cluster_id {
            return Err(crate::denial::AuthorityError::Denied("cluster join token belongs to a different cluster"));
        }
        token.verify_integrity(&self.cluster_secret_ref)?;
        if now_epoch >= token.expires_at_epoch {
            return Err(crate::denial::AuthorityError::Denied("cluster join token has expired"));
        }
        if self.redeemed_by_id.contains_key(&token.token_id) {
            return Err(crate::denial::AuthorityError::Denied("cluster join token has already been redeemed"));
        }
        if self.redeemed_nonces.contains(&token.nonce_blake3) {
            return Err(crate::denial::AuthorityError::Denied("cluster join token nonce replay detected"));
        }
        if self.redeemed_by_id.len() >= MAX_REDEEMED_JOIN_TOKENS {
            return Err(crate::denial::AuthorityError::Denied("cluster join token redemption ledger is full"));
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
        Ok(receipt)
    }

    /// Re-hydrate a previously persisted redemption record (for shell restart recovery).
    ///
    /// # Errors
    /// Returns [`crate::denial::AuthorityError`] on cluster mismatch, malformed record, or replay.
    pub fn record_persisted_redemption(&mut self, redemption: JoinTokenRedemption) -> crate::denial::Result<()> {
        validate_join_slug("token_id", &redemption.token_id)?;
        validate_join_slug("node_id", &redemption.node_id)?;
        if redemption.cluster_id != self.cluster_id {
            return Err(crate::denial::AuthorityError::Denied("persisted redemption belongs to a different cluster"));
        }
        check_canonical_ref(&redemption.nonce_blake3, "nonce_blake3")?;
        check_canonical_ref(&redemption.token_digest_blake3, "token_digest_blake3")?;
        if self.redeemed_by_id.contains_key(&redemption.token_id)
            || self.redeemed_nonces.contains(&redemption.nonce_blake3)
        {
            return Err(crate::denial::AuthorityError::Denied("duplicate persisted join token redemption"));
        }
        if self.redeemed_by_id.len() >= MAX_REDEEMED_JOIN_TOKENS {
            return Err(crate::denial::AuthorityError::Denied("cluster join token redemption ledger is full"));
        }
        self.redeemed_nonces.insert(redemption.nonce_blake3.clone());
        self.redeemed_by_id.insert(redemption.token_id.clone(), redemption);
        Ok(())
    }
}

fn validate_join_slug(field: &'static str, value: &str) -> crate::denial::Result<()> {
    if value.is_empty() {
        return Err(crate::denial::AuthorityError::Empty { field });
    }
    if value.len() > MAX_JOIN_IDENTIFIER_BYTES {
        return Err(crate::denial::AuthorityError::Denied("cluster join identifier exceeds length bound"));
    }
    if value.starts_with('.') || value.contains("..") {
        return Err(crate::denial::AuthorityError::Denied("cluster join identifier contains invalid dot segment"));
    }
    if !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':')) {
        return Err(crate::denial::AuthorityError::Denied("cluster join identifier contains forbidden characters"));
    }
    Ok(())
}

fn check_canonical_ref(value: &str, field: &'static str) -> crate::denial::Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| crate::denial::AuthorityError::ContentRef {
        context: crate::denial::RefContext::Expected(field),
        value: alloc::string::String::from(value),
        error,
    })
}

fn compute_join_token_digest(input: &JoinTokenIssueInput<'_>) -> alloc::string::String {
    let head = [
        input.token_id.as_bytes(),
        input.cluster_id.as_bytes(),
        input.role.as_str().as_bytes(),
    ];
    let tail = [
        input.nonce_blake3.as_bytes(),
        input.issuer_ref.as_bytes(),
        input.cluster_secret_ref.as_bytes(),
    ];
    let capacity = head
        .iter()
        .chain(tail.iter())
        .map(|field| field.len().saturating_add(8))
        .sum::<usize>()
        .saturating_add(8);
    let mut bytes = alloc::vec::Vec::with_capacity(capacity);
    for field in head {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field);
    }
    bytes.extend_from_slice(&input.expires_at_epoch.to_le_bytes());
    for field in tail {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field);
    }
    molten_preserves_core::identity::domain_ref(CLUSTER_JOIN_TOKEN_DOMAIN, &bytes).into_string()
}

fn ct_eq_str(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    const ISSUER_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
    const NONCE_1: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const NONCE_2: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn join_token_redemption_rejects_replay_expiry_tampering_and_wrong_cluster() {
        let mut ledger = JoinTokenLedger::new("aspen-prod", SECRET_REF).expect("ledger");
        let token = ClusterJoinToken::issue(&JoinTokenIssueInput {
            token_id: "join-001",
            cluster_id: "aspen-prod",
            role: JoinRole::Learner,
            expires_at_epoch: 100,
            nonce_blake3: NONCE_1,
            issuer_ref: ISSUER_REF,
            cluster_secret_ref: SECRET_REF,
        })
        .expect("issue token");

        // Expired token fails closed (at or after expires_at_epoch).
        assert!(ledger.redeem(&token, "node-a", 100).is_err());
        assert!(ledger.redeem(&token, "node-a", 101).is_err());

        // Tampered role fails closed.
        let mut tampered_role = token.clone();
        tampered_role.role = JoinRole::Voter;
        assert!(ledger.redeem(&tampered_role, "node-a", 50).is_err());

        // Tampered digest fails closed.
        let mut tampered_digest = token.clone();
        tampered_digest.digest_blake3 = alloc::string::String::from(ISSUER_REF);
        assert!(ledger.redeem(&tampered_digest, "node-a", 50).is_err());

        // Wrong cluster fails closed.
        let wrong_cluster = ClusterJoinToken::issue(&JoinTokenIssueInput {
            token_id: "join-002",
            cluster_id: "aspen-staging",
            role: JoinRole::Voter,
            expires_at_epoch: 200,
            nonce_blake3: NONCE_2,
            issuer_ref: ISSUER_REF,
            cluster_secret_ref: SECRET_REF,
        })
        .expect("wrong cluster token");
        assert!(ledger.redeem(&wrong_cluster, "node-a", 50).is_err());

        // First valid redemption succeeds.
        let receipt = ledger.redeem(&token, "node-a", 50).expect("valid redeem");
        assert_eq!(receipt.node_id, "node-a");
        assert_eq!(receipt.role, JoinRole::Learner);
        assert_eq!(ledger.redeemed_count(), 1);
        assert!(ledger.is_redeemed("join-001"));

        // Replay of the same token fails closed.
        assert!(ledger.redeem(&token, "node-b", 51).is_err());

        // Distinct token_id reusing the same nonce fails closed.
        let nonce_replay = ClusterJoinToken::issue(&JoinTokenIssueInput {
            token_id: "join-003",
            cluster_id: "aspen-prod",
            role: JoinRole::Worker,
            expires_at_epoch: 200,
            nonce_blake3: NONCE_1,
            issuer_ref: ISSUER_REF,
            cluster_secret_ref: SECRET_REF,
        })
        .expect("nonce replay token");
        assert!(ledger.redeem(&nonce_replay, "node-c", 52).is_err());
    }
}
