//! Domain-separated wire encoding, validation, and constant-time MAC helpers for trust anchors.
// r[impl molten.authority.trust_domain_isolation]

use molten_preserves_core::identity::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) const MAX_CLUSTER_SLUG_BYTES: usize = 128;
pub(super) const MAX_SCOPE_BYTES: usize = 256;
pub(super) const MAX_LISTENER_ADDR_BYTES: usize = 64;

pub(super) struct WireMacInputs<'a> {
    pub(super) wire_domain: &'a str,
    pub(super) cluster_id: &'a str,
    pub(super) anchor_ref: &'a str,
    pub(super) ca_key_ref: &'a str,
    pub(super) subject_ref: &'a str,
    pub(super) scope: &'a str,
    pub(super) nonce_ref: &'a str,
    pub(super) expires_at_secs: u64,
}

pub(super) struct EncodeWireTokenInput<'a> {
    pub(super) wire_prefix: &'a str,
    pub(super) cluster_id: &'a str,
    pub(super) expires_at_secs: u64,
    pub(super) nonce_ref: &'a str,
    pub(super) digest_blake3: &'a str,
}

pub(super) struct WireTokenExpectation {
    pub(super) domain: &'static str,
    pub(super) prefix: &'static str,
}

pub(super) struct ParsedWireToken<'a> {
    pub(super) cluster_id: &'a str,
    pub(super) expires_at_secs: u64,
    pub(super) nonce_ref: &'a str,
    pub(super) digest_blake3: &'a str,
}

pub(super) fn validate_cluster_slug(value: &str) -> core::result::Result<(), TrustDomainDenial> {
    if value.is_empty() || value.len() > MAX_CLUSTER_SLUG_BYTES {
        return Err(TrustDomainDenial::InvalidField("cluster_id must be 1..=128 ASCII bytes"));
    }
    if value.starts_with('.') || value.contains("..") {
        return Err(TrustDomainDenial::InvalidField("cluster_id must not contain dot segments"));
    }
    let is_allowed = value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if !is_allowed {
        return Err(TrustDomainDenial::InvalidField("cluster_id contains forbidden characters"));
    }
    Ok(())
}

pub(super) fn validate_scope(value: &str) -> core::result::Result<(), TrustDomainDenial> {
    if value.is_empty() || value.len() > MAX_SCOPE_BYTES {
        return Err(TrustDomainDenial::InvalidField("scope must be 1..=256 bytes"));
    }
    if value.bytes().any(|byte| byte.is_ascii_control() || byte == b'|') {
        return Err(TrustDomainDenial::InvalidField("scope contains forbidden control or delimiter bytes"));
    }
    Ok(())
}

pub(super) fn validate_canonical_ref(value: &str, field: &'static str) -> core::result::Result<(), TrustDomainDenial> {
    if validate_ref(value).is_err() {
        return Err(TrustDomainDenial::InvalidCanonicalRef { field });
    }
    Ok(())
}

pub(super) fn validate_dev_loopback_listener(addr: &str) -> core::result::Result<(), TrustDomainDenial> {
    if addr.is_empty() || addr.len() > MAX_LISTENER_ADDR_BYTES {
        return Err(TrustDomainDenial::NonLoopbackDevListener);
    }
    let port_str = addr
        .strip_prefix("127.0.0.1:")
        .or_else(|| addr.strip_prefix("[::1]:"))
        .or_else(|| addr.strip_prefix("localhost:"))
        .ok_or(TrustDomainDenial::NonLoopbackDevListener)?;
    let port = port_str.parse::<u16>().map_err(|_| TrustDomainDenial::NonLoopbackDevListener)?;
    if port == 0 {
        return Err(TrustDomainDenial::NonLoopbackDevListener);
    }
    Ok(())
}

pub(super) fn compute_anchor_ref(wire_domain: &str, parts: &[&str]) -> String {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(wire_domain.len() as u64).to_le_bytes());
    bytes.extend_from_slice(wire_domain.as_bytes());
    for part in parts {
        bytes.extend_from_slice(&(part.len() as u64).to_le_bytes());
        bytes.extend_from_slice(part.as_bytes());
    }
    domain_ref(wire_domain, &bytes).into_string()
}

pub(super) fn compute_wire_mac(inputs: &WireMacInputs<'_>) -> String {
    let fields = [
        inputs.wire_domain.as_bytes(),
        inputs.cluster_id.as_bytes(),
        inputs.anchor_ref.as_bytes(),
        inputs.ca_key_ref.as_bytes(),
        inputs.subject_ref.as_bytes(),
        inputs.scope.as_bytes(),
        inputs.nonce_ref.as_bytes(),
    ];
    let mut bytes = Vec::new();
    for field in fields {
        bytes.extend_from_slice(&(field.len() as u64).to_le_bytes());
        bytes.extend_from_slice(field);
    }
    bytes.extend_from_slice(&inputs.expires_at_secs.to_le_bytes());
    domain_ref(inputs.wire_domain, &bytes).into_string()
}

pub(super) fn encode_wire_token(input: &EncodeWireTokenInput<'_>) -> String {
    format!(
        "{}{}|{}|{}|{}",
        input.wire_prefix, input.cluster_id, input.expires_at_secs, input.nonce_ref, input.digest_blake3
    )
}

pub(super) fn parse_wire_token<'a>(
    raw: &'a str,
    expected: WireTokenExpectation,
) -> core::result::Result<ParsedWireToken<'a>, TrustDomainDenial> {
    let body = match raw.strip_prefix(expected.prefix) {
        Some(rest) => rest,
        None => {
            if raw.starts_with(DEV_TRUST_WIRE_PREFIX) {
                return Err(TrustDomainDenial::CrossDomainWireToken {
                    expected_domain: expected.domain,
                    actual_domain: DEV_TRUST_WIRE_DOMAIN,
                });
            }
            if raw.starts_with(PRODUCTION_TRUST_WIRE_PREFIX) {
                return Err(TrustDomainDenial::CrossDomainWireToken {
                    expected_domain: expected.domain,
                    actual_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
                });
            }
            return Err(TrustDomainDenial::MalformedWireToken("missing authenticated trust domain wire prefix"));
        }
    };

    let mut parts = body.split('|');
    let cluster_id = parts.next().ok_or(TrustDomainDenial::MalformedWireToken("missing cluster_id"))?;
    let expires_raw = parts.next().ok_or(TrustDomainDenial::MalformedWireToken("missing expires_at_secs"))?;
    let nonce_ref = parts.next().ok_or(TrustDomainDenial::MalformedWireToken("missing nonce_ref"))?;
    let digest_blake3 = parts.next().ok_or(TrustDomainDenial::MalformedWireToken("missing digest_blake3"))?;
    if parts.next().is_some() {
        return Err(TrustDomainDenial::MalformedWireToken("unexpected trailing wire token segment"));
    }

    validate_cluster_slug(cluster_id)?;
    let expires_at_secs = expires_raw
        .parse::<u64>()
        .map_err(|_| TrustDomainDenial::MalformedWireToken("invalid expires_at_secs"))?;
    if expires_at_secs == 0 {
        return Err(TrustDomainDenial::MalformedWireToken("expires_at_secs must be > 0"));
    }
    validate_canonical_ref(nonce_ref, "nonce_ref")?;
    validate_canonical_ref(digest_blake3, "digest_blake3")?;

    Ok(ParsedWireToken {
        cluster_id,
        expires_at_secs,
        nonce_ref,
        digest_blake3,
    })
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
