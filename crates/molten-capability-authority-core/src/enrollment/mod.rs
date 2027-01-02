//! Single-use, cluster-bound `ClusterJoinToken` and deterministic redemption ledger.
//!
//! Pure `#![no_std]` + `alloc`: rejects expired, replayed (by token ID or nonce), tampered, or
//! wrong-cluster join tokens fail-closed.

mod store;
#[cfg(test)]
mod tests;

pub use store::JoinTokenLedger;
pub use store::JoinTokenLedgerConfig;
pub use store::JoinTokenRedemption;

pub use crate::onboarding::*;

/// Domain separation context for computing [`ClusterJoinToken::digest_blake3`].
pub const CLUSTER_JOIN_TOKEN_DOMAIN: &str = "aspen.authority.cluster-join-token.v1";
/// Maximum number of redeemed join tokens tracked in a [`JoinTokenLedger`].
pub const MAX_REDEEMED_JOIN_TOKENS: usize = 16_384;
/// Maximum byte length of `token_id`, `cluster_id`, or `node_id`.
pub const MAX_JOIN_IDENTIFIER_BYTES: usize = 128;

/// Cluster membership role granted upon redeeming a [`ClusterJoinToken`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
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
    /// Returns [`crate::denial::KernelError::Denied`] for any unknown role.
    pub fn parse(raw: &str) -> crate::denial::Result<Self> {
        match raw {
            "voter" => Ok(Self::Voter),
            "learner" => Ok(Self::Learner),
            "witness" => Ok(Self::Witness),
            "worker" => Ok(Self::Worker),
            _ => Err(crate::denial::KernelError::Denied("unsupported cluster join role")),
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
    /// Returns [`crate::denial::KernelError`] if any identifier, ref, or expiry bound is
    /// invalid.
    pub fn issue(input: &JoinTokenIssueInput<'_>) -> crate::denial::Result<Self> {
        validate_join_slug(crate::wire::FieldLabel("token_id"), input.token_id)?;
        validate_join_slug(crate::wire::FieldLabel("cluster_id"), input.cluster_id)?;
        if input.expires_at_epoch == 0 {
            return Err(crate::denial::KernelError::Denied("join token expires_at_epoch must be > 0"));
        }
        check_canonical_ref(input.nonce_blake3, crate::wire::FieldLabel("nonce_blake3"))?;
        check_canonical_ref(input.issuer_ref, crate::wire::FieldLabel("issuer_ref"))?;
        check_canonical_ref(input.cluster_secret_ref, crate::wire::FieldLabel("cluster_secret_ref"))?;

        let digest_blake3 = compute_join_token_digest(input);
        debug_assert!(input.expires_at_epoch > 0);
        debug_assert!(!digest_blake3.is_empty());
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
    /// Returns [`crate::denial::KernelError`] on malformed fields or digest mismatch
    /// (tampering).
    pub fn verify_integrity(&self, cluster_secret_ref: &str) -> crate::denial::Result<()> {
        validate_join_slug(crate::wire::FieldLabel("token_id"), &self.token_id)?;
        validate_join_slug(crate::wire::FieldLabel("cluster_id"), &self.cluster_id)?;
        if self.expires_at_epoch == 0 {
            return Err(crate::denial::KernelError::Denied("join token expires_at_epoch must be > 0"));
        }
        check_canonical_ref(&self.nonce_blake3, crate::wire::FieldLabel("nonce_blake3"))?;
        check_canonical_ref(&self.issuer_ref, crate::wire::FieldLabel("issuer_ref"))?;
        check_canonical_ref(&self.digest_blake3, crate::wire::FieldLabel("digest_blake3"))?;
        check_canonical_ref(cluster_secret_ref, crate::wire::FieldLabel("cluster_secret_ref"))?;

        let expected = compute_join_token_digest(&JoinTokenIssueInput {
            token_id: &self.token_id,
            cluster_id: &self.cluster_id,
            role: self.role,
            expires_at_epoch: self.expires_at_epoch,
            nonce_blake3: &self.nonce_blake3,
            issuer_ref: &self.issuer_ref,
            cluster_secret_ref,
        });
        if !crate::wire::constant_time_eq_str(crate::wire::TextPair {
            left: &self.digest_blake3,
            right: &expected,
        }) {
            return Err(crate::denial::KernelError::Denied("cluster join token digest verification failed"));
        }
        debug_assert!(self.expires_at_epoch > 0);
        debug_assert_eq!(self.digest_blake3, expected);
        Ok(())
    }
}

pub(super) fn validate_join_slug(field: crate::wire::FieldLabel, value: &str) -> crate::denial::Result<()> {
    if value.is_empty() {
        return Err(crate::denial::KernelError::Empty { field: field.0 });
    }
    if value.len() > MAX_JOIN_IDENTIFIER_BYTES {
        return Err(crate::denial::KernelError::Denied("cluster join identifier exceeds length bound"));
    }
    if value.starts_with('.') || value.contains("..") {
        return Err(crate::denial::KernelError::Denied("cluster join identifier contains invalid dot segment"));
    }
    if !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':')) {
        return Err(crate::denial::KernelError::Denied("cluster join identifier contains forbidden characters"));
    }
    Ok(())
}

pub(super) fn check_canonical_ref(value: &str, field: crate::wire::FieldLabel) -> crate::denial::Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| crate::denial::KernelError::ContentRef {
        context: crate::denial::RefContext::Expected(field.0),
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
    let capacity_bytes = head
        .iter()
        .chain(tail.iter())
        .map(|field| field.len().saturating_add(8))
        .sum::<usize>()
        .saturating_add(8);
    let mut bytes = alloc::vec::Vec::with_capacity(capacity_bytes);
    for field in head {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field);
    }
    bytes.extend_from_slice(&input.expires_at_epoch.to_le_bytes());
    for field in tail {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field);
    }
    let digest = molten_preserves_core::identity::domain_ref(CLUSTER_JOIN_TOKEN_DOMAIN, &bytes).into_string();
    debug_assert_eq!(bytes.len(), capacity_bytes);
    debug_assert!(!digest.is_empty());
    digest
}
