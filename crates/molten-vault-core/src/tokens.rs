//! Optional capability-token authorization for Aspen Vault secret fetches.
//!
//! Capability tokens are MAC-authenticated bearer claims bound to `(token_id, machine, unit,
//! secret_id, expires_ms)`. Verification is strictly fail-closed: any malformed token, invalid
//! MAC, expiration, or scope mismatch is rejected before any envelope is opened.

/// Canonical wire prefix for Aspen vault capability tokens.
pub const CAPABILITY_TOKEN_PREFIX: &str = "aspen.cap.v1.";
/// Maximum permitted encoded byte length of a capability token.
pub const MAX_CAPABILITY_TOKEN_BYTES: u64 = 2_048;

const CAPABILITY_KEY_CONTEXT: &str = "aspen.vault.capability-authority-key.v1";
const CAPABILITY_MAC_DOMAIN: &[u8] = b"aspen.vault.capability-token.v1\0";
const MAX_CAPABILITY_PAYLOAD_BYTES: usize = 768;

/// 32-byte key used to authenticate Aspen vault capability tokens via BLAKE3 keyed MAC.
#[derive(Clone)]
#[derive(zeroize::Zeroize)]
#[derive(zeroize::ZeroizeOnDrop)]
pub struct CapabilityAuthorityKey([u8; 32]);

impl CapabilityAuthorityKey {
    /// Construct from 32 raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Derive a domain-separated capability signing key from the cluster KEK.
    #[must_use]
    pub fn derive_from_kek(kek: &crate::policy::ClusterKek) -> Self {
        let derived = blake3::derive_key(CAPABILITY_KEY_CONTEXT, kek.as_bytes());
        Self(derived)
    }

    /// Borrow the 32-byte MAC key material.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl core::fmt::Debug for CapabilityAuthorityKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CapabilityAuthorityKey([REDACTED])")
    }
}

/// Scope claims encoded inside an Aspen vault capability token.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityClaims {
    pub token_id: alloc::string::String,
    pub machine: alloc::string::String,
    pub unit: alloc::string::String,
    pub secret_id: crate::identity::SecretId,
    pub expires_ms: u64,
}

impl CapabilityClaims {
    /// Validate all fields of this capability claim set.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if any slug, unit, secret id, or
    /// expiry is invalid.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        crate::identity::validate_slug(crate::identity::FieldName("capability.token_id"), &self.token_id)?;
        crate::identity::validate_slug(crate::identity::FieldName("capability.machine"), &self.machine)?;
        crate::identity::validate_unit_name(&self.unit)?;
        self.secret_id.validate()?;
        if self.expires_ms == 0 {
            return Err(crate::identity::SecretError::validation("capability.expires_ms must be > 0"));
        }
        Ok(())
    }

    /// Canonical UTF-8 payload string committed under the BLAKE3 keyed MAC.
    #[must_use]
    pub fn canonical_payload(&self) -> alloc::string::String {
        alloc::format!(
            "id={};machine={};unit={};secret={};exp={}",
            self.token_id,
            self.machine,
            self.unit,
            self.secret_id.canonical_string(),
            self.expires_ms,
        )
    }

    fn parse_canonical_payload(raw: &str) -> core::result::Result<Self, crate::identity::SecretError> {
        let mut token_id: Option<&str> = None;
        let mut machine: Option<&str> = None;
        let mut unit: Option<&str> = None;
        let mut secret: Option<&str> = None;
        let mut exp: Option<&str> = None;

        for field in raw.split(';') {
            let Some((key, value)) = field.split_once('=') else {
                return Err(unauthorized("malformed capability token claim"));
            };
            match key {
                "id" if token_id.is_none() => token_id = Some(value),
                "machine" if machine.is_none() => machine = Some(value),
                "unit" if unit.is_none() => unit = Some(value),
                "secret" if secret.is_none() => secret = Some(value),
                "exp" if exp.is_none() => exp = Some(value),
                _ => return Err(unauthorized("unknown or duplicate capability token claim")),
            }
        }

        let token_id = token_id.ok_or_else(|| unauthorized("capability token missing id"))?;
        let machine = machine.ok_or_else(|| unauthorized("capability token missing machine"))?;
        let unit = unit.ok_or_else(|| unauthorized("capability token missing unit"))?;
        let secret_raw = secret.ok_or_else(|| unauthorized("capability token missing secret"))?;
        let exp_raw = exp.ok_or_else(|| unauthorized("capability token missing exp"))?;

        let secret_id = crate::identity::SecretId::parse(secret_raw)
            .map_err(|_| unauthorized("capability token has invalid secret id"))?;
        let expires_ms = exp_raw.parse::<u64>().map_err(|_| unauthorized("capability token has invalid expiry"))?;
        let claims = Self {
            token_id: alloc::string::String::from(token_id),
            machine: alloc::string::String::from(machine),
            unit: alloc::string::String::from(unit),
            secret_id,
            expires_ms,
        };
        claims.validate().map_err(|_| unauthorized("capability token failed claim validation"))?;
        debug_assert!(claims.expires_ms > 0);
        debug_assert!(!claims.token_id.is_empty());
        Ok(claims)
    }
}

/// Input parameters for [`verify_capability_token`].
pub struct VerifyCapabilityInput<'a> {
    pub key: &'a CapabilityAuthorityKey,
    pub token: &'a str,
    pub expected_id: &'a crate::identity::SecretId,
    pub expected_machine: &'a str,
    pub expected_unit: &'a str,
    pub now_ms: u64,
}

/// Verified capability claims returned by [`verify_capability_token`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifiedCapabilityClaims {
    pub claims: CapabilityClaims,
    /// Content-addressed `blake3:<hex>` digest of the canonical capability token.
    pub claim_ref: alloc::string::String,
}

fn unauthorized(msg: &str) -> crate::identity::SecretError {
    crate::identity::SecretError::Unauthorized(alloc::string::String::from(msg))
}

fn compute_token_mac_hex(key: &CapabilityAuthorityKey, payload_bytes: &[u8]) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new_keyed(key.as_bytes());
    hasher.update(CAPABILITY_MAC_DOMAIN);
    hasher.update(payload_bytes);
    alloc::string::String::from(hasher.finalize().to_hex().as_str())
}

/// Issue an authenticated Aspen vault capability token for `claims`.
///
/// # Errors
/// Returns [`crate::identity::SecretError::Validation`] if `claims` fails validation or exceeds
/// payload bounds.
pub fn issue_capability_token(
    key: &CapabilityAuthorityKey,
    claims: &CapabilityClaims,
) -> core::result::Result<alloc::string::String, crate::identity::SecretError> {
    claims.validate()?;
    let payload = claims.canonical_payload();
    if payload.len() > MAX_CAPABILITY_PAYLOAD_BYTES {
        return Err(crate::identity::SecretError::validation("capability payload exceeds maximum length"));
    }
    let payload_hex = crate::identity::encoding::encode_lower_hex(payload.as_bytes());
    let mac_hex = compute_token_mac_hex(key, payload.as_bytes());
    Ok(alloc::format!("{CAPABILITY_TOKEN_PREFIX}{payload_hex}.{mac_hex}"))
}

/// Verify a capability token fail-closed against `(expected_id, expected_machine, expected_unit,
/// now_ms)`.
///
/// # Errors
/// Returns [`crate::identity::SecretError::Unauthorized`] if the token is malformed, has a bad
/// MAC, is expired, or does not match the requested machine, unit, or secret identifier.
pub fn verify_capability_token(
    input: &VerifyCapabilityInput<'_>,
) -> core::result::Result<VerifiedCapabilityClaims, crate::identity::SecretError> {
    if input.token.is_empty() || (input.token.len() as u64) > MAX_CAPABILITY_TOKEN_BYTES {
        return Err(unauthorized("capability token length is out of bounds"));
    }
    let Some(rest) = input.token.strip_prefix(CAPABILITY_TOKEN_PREFIX) else {
        return Err(unauthorized("capability token prefix is invalid"));
    };
    let Some((payload_hex, mac_hex)) = rest.split_once('.') else {
        return Err(unauthorized("capability token format is invalid"));
    };
    if mac_hex.len() != 64 || mac_hex.contains('.') {
        return Err(unauthorized("capability token MAC format is invalid"));
    }
    let payload_bytes = crate::identity::encoding::decode_lower_hex_bytes(payload_hex, MAX_CAPABILITY_PAYLOAD_BYTES)
        .map_err(|_| unauthorized("capability token payload hex is invalid"))?;
    let expected_mac = compute_token_mac_hex(input.key, &payload_bytes);
    if !crate::identity::encoding::ct_eq_str([mac_hex, &expected_mac]) {
        return Err(unauthorized("capability token MAC verification failed"));
    }

    let payload_str =
        core::str::from_utf8(&payload_bytes).map_err(|_| unauthorized("capability token payload is not UTF-8"))?;
    let claims = CapabilityClaims::parse_canonical_payload(payload_str)?;
    if input.now_ms >= claims.expires_ms {
        return Err(unauthorized("capability token has expired"));
    }
    if claims.machine != input.expected_machine {
        return Err(unauthorized("capability token machine does not match requester"));
    }
    if claims.unit != input.expected_unit {
        return Err(unauthorized("capability token unit does not match requester"));
    }
    if claims.secret_id != *input.expected_id {
        return Err(unauthorized("capability token secret scope does not match requested secret"));
    }

    let claim_ref = alloc::format!("blake3:{}", blake3::hash(input.token.as_bytes()).to_hex());
    debug_assert!(input.now_ms < claims.expires_ms);
    debug_assert!(claim_ref.starts_with("blake3:"));
    Ok(VerifiedCapabilityClaims { claims, claim_ref })
}
