//! Wire request bodies, UKI measurement reconciliation, base64 decoding, and audit query parsing.

use base64::Engine;

const DEFAULT_AUDIT_LIMIT: u64 = 100;

#[derive(serde::Deserialize)]
#[serde(untagged)]
#[octet::sealed_enum]
pub(super) enum SecretIdWire {
    Canonical(String),
    Structured(molten_vault_core::SecretId),
}

impl SecretIdWire {
    pub(super) fn into_secret_id(
        self,
    ) -> core::result::Result<molten_vault_core::SecretId, molten_vault_core::SecretError> {
        match self {
            Self::Canonical(raw) => molten_vault_core::SecretId::parse(&raw),
            Self::Structured(id) => {
                id.validate()?;
                Ok(id)
            }
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PutSecretBody {
    pub(super) id: SecretIdWire,
    pub(super) plaintext_b64: Option<String>,
    pub(super) envelope: Option<molten_vault_core::EnvelopeCiphertext>,
    pub(super) acl: Option<molten_vault_core::SecretAcl>,
}

/// Wire-compatible JSON request body for `POST /v1/secrets/fetch` and Iroh ALPN
/// `/onix/secrets/1`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretFetchRequest {
    pub id: String,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured_uki_blake3: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FetchSecretBody {
    pub(super) id: SecretIdWire,
    pub(super) unit: String,
    pub(super) machine: Option<String>,
    pub(super) capability_token: Option<String>,
    pub(super) measured_uki_blake3: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RevokeMachineBody {
    pub(super) machine: String,
    pub(super) reason: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RestoreMachineBody {
    pub(super) machine: String,
}

pub(super) fn reconcile_measured_uki<'a>(
    header_uki: Option<&'a str>,
    body_uki: Option<&'a str>,
) -> core::result::Result<Option<&'a str>, ()> {
    let hdr = header_uki.map(str::trim).filter(|s| !s.is_empty());
    let body = body_uki.map(str::trim).filter(|s| !s.is_empty());
    match (hdr, body) {
        (Some(h), Some(b)) => {
            if h == b {
                Ok(Some(h))
            } else {
                Err(())
            }
        }
        (Some(h), None) => Ok(Some(h)),
        (None, Some(b)) => Ok(Some(b)),
        (None, None) => Ok(None),
    }
}

pub(super) fn decode_plaintext_b64(
    encoded: &str,
) -> core::result::Result<molten_vault_core::SecretPlaintext, crate::AuthorityResponse> {
    let raw = base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).map_err(|err| {
        crate::AuthorityResponse::error(
            400,
            "secret_invalid_base64",
            format!("plaintext_b64 is not valid base64: {err}"),
        )
    })?;
    Ok(molten_vault_core::SecretPlaintext::new(raw))
}

pub(super) fn parse_audit_limit(query: Option<&str>) -> core::result::Result<u64, crate::AuthorityResponse> {
    let Some(raw_query) = query.filter(|q| !q.is_empty()) else {
        return Ok(DEFAULT_AUDIT_LIMIT);
    };
    let mut max_events = DEFAULT_AUDIT_LIMIT;
    for pair in raw_query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            return Err(crate::AuthorityResponse::error(
                400,
                "vault_query",
                format!("malformed query parameter `{pair}`"),
            ));
        };
        if key != "limit" {
            return Err(crate::AuthorityResponse::error(
                400,
                "vault_query",
                format!("unknown query parameter `{key}` on /v1/secrets/audit"),
            ));
        }
        let parsed = value.parse::<u64>().map_err(|_| {
            crate::AuthorityResponse::error(
                400,
                "vault_query",
                format!("`limit` must be an integer in 1..={}", molten_vault_core::MAX_AUDIT_EVENTS),
            )
        })?;
        if parsed == 0 || parsed > molten_vault_core::MAX_AUDIT_EVENTS {
            return Err(crate::AuthorityResponse::error(
                400,
                "vault_query",
                format!("`limit` must be an integer in 1..={}", molten_vault_core::MAX_AUDIT_EVENTS),
            ));
        }
        max_events = parsed;
    }
    debug_assert!(max_events >= 1);
    debug_assert!(max_events <= molten_vault_core::MAX_AUDIT_EVENTS);
    Ok(max_events)
}
