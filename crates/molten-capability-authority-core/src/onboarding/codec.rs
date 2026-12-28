//! Field validation, MAC digest, and constant-time equality helpers for bound join tokens.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

use molten_preserves_core::identity::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) struct BoundFieldsView<'a> {
    pub(super) token_id: &'a str,
    pub(super) audience: &'a str,
    pub(super) target_endpoint: &'a str,
    pub(super) wire_domain: &'a str,
    pub(super) config_epoch: u64,
    pub(super) expires_at_epoch: u64,
}

pub(super) struct BoundDigestInputs<'a> {
    pub(super) wire_domain: &'a str,
    pub(super) token_id: &'a str,
    pub(super) audience: &'a str,
    pub(super) target_endpoint: &'a str,
    pub(super) role: BootstrapJoinRole,
    pub(super) config_epoch: u64,
    pub(super) expires_at_epoch: u64,
    pub(super) nonce_blake3: &'a str,
    pub(super) issuer_ref: &'a str,
    pub(super) cluster_secret_ref: &'a str,
}

pub(super) fn compute_bound_digest(inputs: &BoundDigestInputs<'_>) -> String {
    let mut bytes = Vec::new();
    for field in [
        inputs.wire_domain.as_bytes(),
        inputs.token_id.as_bytes(),
        inputs.audience.as_bytes(),
        inputs.target_endpoint.as_bytes(),
        inputs.role.as_str().as_bytes(),
        inputs.nonce_blake3.as_bytes(),
        inputs.issuer_ref.as_bytes(),
        inputs.cluster_secret_ref.as_bytes(),
    ] {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field);
    }
    bytes.extend_from_slice(&inputs.config_epoch.to_le_bytes());
    bytes.extend_from_slice(&inputs.expires_at_epoch.to_le_bytes());
    domain_ref(BOUND_JOIN_TOKEN_DOMAIN, &bytes).into_string()
}

pub(super) fn validate_bound_slug(value: &str, reason: &'static str) -> core::result::Result<(), JoinTokenDenial> {
    if value.is_empty()
        || value.len() > crate::join_token::MAX_JOIN_IDENTIFIER_BYTES
        || value.starts_with('.')
        || value.contains("..")
    {
        return Err(JoinTokenDenial::InvalidField(reason));
    }
    let is_valid = value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':'));
    if !is_valid {
        return Err(JoinTokenDenial::InvalidField(reason));
    }
    Ok(())
}

pub(super) fn validate_target_endpoint(value: &str) -> core::result::Result<(), JoinTokenDenial> {
    if value.is_empty() || value.len() > MAX_TARGET_ENDPOINT_BYTES {
        return Err(JoinTokenDenial::InvalidField("target_endpoint must be 1..=256 bytes"));
    }
    if value.bytes().any(|b| b.is_ascii_control() || b == b'|' || b.is_ascii_whitespace()) {
        return Err(JoinTokenDenial::InvalidField("target_endpoint contains forbidden characters"));
    }
    Ok(())
}

pub(super) fn validate_wire_domain(value: &str) -> core::result::Result<(), JoinTokenDenial> {
    if value.is_empty() || value.len() > MAX_WIRE_DOMAIN_BYTES {
        return Err(JoinTokenDenial::InvalidField("wire_domain must be 1..=128 bytes"));
    }
    if !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')) {
        return Err(JoinTokenDenial::InvalidField("wire_domain contains forbidden characters"));
    }
    Ok(())
}

pub(super) fn validate_canonical_join_ref(
    value: &str,
    reason: &'static str,
) -> core::result::Result<(), JoinTokenDenial> {
    if validate_ref(value).is_err() {
        return Err(JoinTokenDenial::InvalidField(reason));
    }
    Ok(())
}

pub(super) fn validate_bound_fields(fields: &BoundFieldsView<'_>) -> core::result::Result<(), JoinTokenDenial> {
    validate_bound_slug(fields.token_id, "invalid token_id")?;
    validate_bound_slug(fields.audience, "invalid audience")?;
    validate_target_endpoint(fields.target_endpoint)?;
    validate_wire_domain(fields.wire_domain)?;
    if fields.config_epoch == 0 {
        return Err(JoinTokenDenial::InvalidField("config_epoch must be > 0"));
    }
    if fields.expires_at_epoch == 0 {
        return Err(JoinTokenDenial::InvalidField("expires_at_epoch must be > 0"));
    }
    Ok(())
}

pub(super) fn constant_time_eq_str(left: &str, right: &str) -> bool {
    let left_bytes = left.as_bytes();
    let right_bytes = right.as_bytes();
    if left_bytes.len() != right_bytes.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&a, &b) in left_bytes.iter().zip(right_bytes.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}
