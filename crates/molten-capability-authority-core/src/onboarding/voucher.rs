//! Pure `#![no_std]` bound [`JoinToken`] binding `(audience, target_endpoint, role, config_epoch,
//! expiry, nonce)` with integrity verification and wire codec.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Parameters for issuing a bound single-use [`JoinToken`].
pub struct BoundJoinTokenIssueInput<'a> {
    pub token_id: &'a str,
    pub audience: &'a str,
    pub target_endpoint: &'a str,
    pub role: BootstrapJoinRole,
    pub config_epoch: u64,
    pub expires_at_epoch: u64,
    pub nonce_blake3: &'a str,
    pub issuer_ref: &'a str,
    pub wire_domain: &'a str,
    pub cluster_secret_ref: &'a str,
}

/// Expected cluster bindings checked when verifying a [`JoinToken`].
pub struct BoundJoinVerificationContext<'a> {
    pub expected_audience: &'a str,
    pub expected_target_endpoint: &'a str,
    pub expected_config_epoch: u64,
    pub expected_wire_domain: &'a str,
    pub cluster_secret_ref: &'a str,
    pub now_epoch: u64,
}

/// Signed, single-use peer-bootstrap join token binding `(audience, target_endpoint, role,
/// config_epoch, expiry, nonce)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinToken {
    pub token_id: String,
    pub audience: String,
    pub target_endpoint: String,
    pub role: BootstrapJoinRole,
    pub config_epoch: u64,
    pub expires_at_epoch: u64,
    pub nonce_blake3: String,
    pub issuer_ref: String,
    pub wire_domain: String,
    pub digest_blake3: String,
}

impl JoinToken {
    /// Issue a validated, integrity-bound [`JoinToken`].
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial`] if any bound field, ref, or epoch bound is invalid.
    pub fn issue(input: &BoundJoinTokenIssueInput<'_>) -> core::result::Result<Self, JoinTokenDenial> {
        codec::validate_bound_fields(&codec::BoundFieldsView {
            token_id: input.token_id,
            audience: input.audience,
            target_endpoint: input.target_endpoint,
            wire_domain: input.wire_domain,
            config_epoch: input.config_epoch,
            expires_at_epoch: input.expires_at_epoch,
        })?;
        codec::validate_canonical_join_ref(input.nonce_blake3, crate::wire::FieldLabel("nonce_blake3"))?;
        codec::validate_canonical_join_ref(input.issuer_ref, crate::wire::FieldLabel("issuer_ref"))?;
        codec::validate_canonical_join_ref(input.cluster_secret_ref, crate::wire::FieldLabel("cluster_secret_ref"))?;

        let digest_blake3 = codec::compute_bound_digest(&codec::BoundDigestInputs {
            wire_domain: input.wire_domain,
            token_id: input.token_id,
            audience: input.audience,
            target_endpoint: input.target_endpoint,
            role: input.role,
            config_epoch: input.config_epoch,
            expires_at_epoch: input.expires_at_epoch,
            nonce_blake3: input.nonce_blake3,
            issuer_ref: input.issuer_ref,
            cluster_secret_ref: input.cluster_secret_ref,
        });

        debug_assert!(input.expires_at_epoch > 0);
        debug_assert!(!digest_blake3.is_empty());
        Ok(Self {
            token_id: String::from(input.token_id),
            audience: String::from(input.audience),
            target_endpoint: String::from(input.target_endpoint),
            role: input.role,
            config_epoch: input.config_epoch,
            expires_at_epoch: input.expires_at_epoch,
            nonce_blake3: String::from(input.nonce_blake3),
            issuer_ref: String::from(input.issuer_ref),
            wire_domain: String::from(input.wire_domain),
            digest_blake3,
        })
    }

    /// Encode this [`JoinToken`] into its canonical wire representation prefixed with
    /// [`JOIN_TOKEN_WIRE_PREFIX`].
    #[must_use]
    pub fn encode_wire(&self) -> String {
        format!(
            "{}{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            JOIN_TOKEN_WIRE_PREFIX,
            self.wire_domain,
            self.token_id,
            self.audience,
            self.target_endpoint,
            self.role.as_str(),
            self.config_epoch,
            self.expires_at_epoch,
            self.nonce_blake3,
            self.issuer_ref,
            self.digest_blake3
        )
    }

    /// Decode a wire [`JoinToken`], rejecting unsigned Iroh routing tickets and voter-promotion
    /// role attempts fail-closed.
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial`] on unsigned tickets, voter-promotion roles, or malformed wire
    /// segments.
    pub fn decode_wire(raw: &str) -> core::result::Result<Self, JoinTokenDenial> {
        reject_unsigned_iroh_ticket(raw)?;
        let body = raw
            .trim()
            .strip_prefix(JOIN_TOKEN_WIRE_PREFIX)
            .ok_or(JoinTokenDenial::MalformedWireToken("missing aspen.join-token.v2 prefix"))?;
        let mut parts = body.split('|');
        let wire_domain = next_part(&mut parts, "wire_domain")?;
        let token_id = next_part(&mut parts, "token_id")?;
        let audience = next_part(&mut parts, "audience")?;
        let target_endpoint = next_part(&mut parts, "target_endpoint")?;
        let role_raw = next_part(&mut parts, "role")?;
        let config_epoch_raw = next_part(&mut parts, "config_epoch")?;
        let expires_raw = next_part(&mut parts, "expires_at_epoch")?;
        let nonce_blake3 = next_part(&mut parts, "nonce_blake3")?;
        let issuer_ref = next_part(&mut parts, "issuer_ref")?;
        let digest_blake3 = next_part(&mut parts, "digest_blake3")?;
        if parts.next().is_some() {
            return Err(JoinTokenDenial::MalformedWireToken("unexpected trailing wire segment"));
        }

        let role = BootstrapJoinRole::parse(role_raw)?;
        let config_epoch = config_epoch_raw
            .parse::<u64>()
            .map_err(|_| JoinTokenDenial::MalformedWireToken("invalid config_epoch"))?;
        let expires_at_epoch = expires_raw
            .parse::<u64>()
            .map_err(|_| JoinTokenDenial::MalformedWireToken("invalid expires_at_epoch"))?;

        codec::validate_bound_fields(&codec::BoundFieldsView {
            token_id,
            audience,
            target_endpoint,
            wire_domain,
            config_epoch,
            expires_at_epoch,
        })?;
        codec::validate_canonical_join_ref(nonce_blake3, crate::wire::FieldLabel("nonce_blake3"))?;
        codec::validate_canonical_join_ref(issuer_ref, crate::wire::FieldLabel("issuer_ref"))?;
        codec::validate_canonical_join_ref(digest_blake3, crate::wire::FieldLabel("digest_blake3"))?;
        debug_assert!(config_epoch > 0);
        debug_assert!(expires_at_epoch > 0);

        Ok(Self {
            token_id: String::from(token_id),
            audience: String::from(audience),
            target_endpoint: String::from(target_endpoint),
            role,
            config_epoch,
            expires_at_epoch,
            nonce_blake3: String::from(nonce_blake3),
            issuer_ref: String::from(issuer_ref),
            wire_domain: String::from(wire_domain),
            digest_blake3: String::from(digest_blake3),
        })
    }

    /// Verify every bound field (`wire_domain`, `audience`, `target_endpoint`, `config_epoch`,
    /// expiry) and constant-time integrity digest against `context`.
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial`] fail-closed on any mismatch, expiry, or tampered digest.
    pub fn verify_binding(
        &self,
        context: &BoundJoinVerificationContext<'_>,
    ) -> core::result::Result<(), JoinTokenDenial> {
        codec::validate_bound_fields(&codec::BoundFieldsView {
            token_id: &self.token_id,
            audience: &self.audience,
            target_endpoint: &self.target_endpoint,
            wire_domain: &self.wire_domain,
            config_epoch: self.config_epoch,
            expires_at_epoch: self.expires_at_epoch,
        })?;
        codec::validate_canonical_join_ref(&self.nonce_blake3, crate::wire::FieldLabel("nonce_blake3"))?;
        codec::validate_canonical_join_ref(&self.issuer_ref, crate::wire::FieldLabel("issuer_ref"))?;
        codec::validate_canonical_join_ref(&self.digest_blake3, crate::wire::FieldLabel("digest_blake3"))?;
        codec::validate_canonical_join_ref(context.cluster_secret_ref, crate::wire::FieldLabel("cluster_secret_ref"))?;

        if self.wire_domain != context.expected_wire_domain {
            return Err(JoinTokenDenial::WireDomainMismatch);
        }
        if self.audience != context.expected_audience {
            return Err(JoinTokenDenial::AudienceMismatch);
        }
        if self.target_endpoint != context.expected_target_endpoint {
            return Err(JoinTokenDenial::TargetEndpointMismatch);
        }
        if self.config_epoch != context.expected_config_epoch {
            return Err(JoinTokenDenial::ConfigEpochMismatch {
                expected_epoch: context.expected_config_epoch,
                actual_epoch: self.config_epoch,
            });
        }
        if context.now_epoch >= self.expires_at_epoch {
            return Err(JoinTokenDenial::TokenExpired {
                expired_at_epoch: self.expires_at_epoch,
                now_epoch: context.now_epoch,
            });
        }

        let expected = codec::compute_bound_digest(&codec::BoundDigestInputs {
            wire_domain: &self.wire_domain,
            token_id: &self.token_id,
            audience: &self.audience,
            target_endpoint: &self.target_endpoint,
            role: self.role,
            config_epoch: self.config_epoch,
            expires_at_epoch: self.expires_at_epoch,
            nonce_blake3: &self.nonce_blake3,
            issuer_ref: &self.issuer_ref,
            cluster_secret_ref: context.cluster_secret_ref,
        });
        if !crate::wire::constant_time_eq_str(crate::wire::TextPair {
            left: &self.digest_blake3,
            right: &expected,
        }) {
            return Err(JoinTokenDenial::DigestVerificationFailed);
        }
        debug_assert_eq!(self.config_epoch, context.expected_config_epoch);
        debug_assert!(context.now_epoch < self.expires_at_epoch);
        Ok(())
    }

    /// Explicitly reject any attempt to present a [`JoinToken`] as Raft voter-promotion authority.
    #[must_use]
    pub const fn refuse_voter_promotion(&self) -> JoinTokenDenial {
        JoinTokenDenial::VoterPromotionForbidden
    }
}

fn next_part<'a>(
    parts: &mut core::str::Split<'a, char>,
    label: &'static str,
) -> core::result::Result<&'a str, JoinTokenDenial> {
    parts.next().ok_or(JoinTokenDenial::MalformedWireToken(label))
}
