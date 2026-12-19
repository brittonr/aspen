//! Canonical BLAKE3 digests, domain-separated hashing, Ed25519 EndpointIds,
//! RFC1918 direct-LAN IPv4 validation, and strict Ed25519 witness signatures.

use core::fmt;
use core::net::Ipv4Addr;

use content_identity_core::Domain;
use content_identity_core::IdentityHasher;
use ed25519_dalek::Signature;
use ed25519_dalek::Signer;
use ed25519_dalek::SigningKey;
use ed25519_dalek::VerifyingKey;
use serde::Deserialize;
use serde::Serialize;

use crate::error::FleetWorldError;

const BLAKE3_PREFIX: &str = "blake3:";
const HEX_LEN_32_BYTES: usize = 64;
const HEX_LEN_64_BYTES: usize = 128;

/// Canonical `blake3:<64 lowercase hex>` content digest reference.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DigestRef(String);

impl DigestRef {
    /// Validate and wrap a canonical `blake3:<64 lowercase hex>` digest string.
    pub fn parse(field: &'static str, value: impl Into<String>) -> Result<Self, FleetWorldError> {
        let value = value.into();
        validate_blake3_str(field, &value)?;
        Ok(Self(value))
    }

    /// Validate a canonical digest string and also reject the all-zero placeholder digest.
    pub fn parse_nonzero(field: &'static str, value: impl Into<String>) -> Result<Self, FleetWorldError> {
        let digest = Self::parse(field, value)?;
        if digest.is_zero() {
            return Err(FleetWorldError::InvalidDigest {
                field,
                detail: "all-zero digest is forbidden".to_string(),
            });
        }
        Ok(digest)
    }

    /// Compute a canonical domain-separated BLAKE3 digest over raw bytes.
    pub fn hash_domain_bytes(domain: &str, bytes: &[u8]) -> Result<Self, FleetWorldError> {
        let mut hasher = domain_hasher(domain)?;
        hasher
            .update_tagged_bytes(b"payload", bytes)
            .map_err(|err| FleetWorldError::IdentityError(err.to_string()))?;
        Ok(finish_digest(hasher))
    }

    /// Return the canonical `blake3:<64-hex>` string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Return true if every byte of the 32-byte digest is zero.
    pub fn is_zero(&self) -> bool {
        self.0.strip_prefix(BLAKE3_PREFIX).is_some_and(|hex_part| hex_part.bytes().all(|byte| byte == b'0'))
    }
}

impl fmt::Display for DigestRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Construct a domain-separated `content-identity-core` BLAKE3 hasher.
pub fn domain_hasher(domain: &str) -> Result<IdentityHasher, FleetWorldError> {
    Domain::new(domain.to_string())
        .map(IdentityHasher::new)
        .map_err(|err| FleetWorldError::IdentityError(err.to_string()))
}

/// Finalize an `IdentityHasher` into a canonical [`DigestRef`].
pub fn finish_digest(hasher: IdentityHasher) -> DigestRef {
    DigestRef(format!("{BLAKE3_PREFIX}{}", hasher.finish().to_hex()))
}

/// Helper to push a tagged UTF-8 string into `IdentityHasher`.
pub fn hash_str(hasher: &mut IdentityHasher, tag: &[u8], value: &str) -> Result<(), FleetWorldError> {
    hasher
        .update_tagged_str(tag, value)
        .map(|_| ())
        .map_err(|err| FleetWorldError::IdentityError(err.to_string()))
}

/// Helper to push tagged bytes into `IdentityHasher`.
pub fn hash_bytes(hasher: &mut IdentityHasher, tag: &[u8], value: &[u8]) -> Result<(), FleetWorldError> {
    hasher
        .update_tagged_bytes(tag, value)
        .map(|_| ())
        .map_err(|err| FleetWorldError::IdentityError(err.to_string()))
}

/// Canonical 64-lowercase-hex Ed25519 Iroh/Kiln/Mantle `EndpointId`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EndpointIdHex(String);

impl EndpointIdHex {
    /// Parse and validate a 64-lowercase-hex Ed25519 public key (valid Curve25519 point, non-weak).
    pub fn parse(field: &'static str, value: impl Into<String>) -> Result<Self, FleetWorldError> {
        let value = value.into();
        let bytes = decode_ed25519_key_bytes(field, &value)?;
        let verifying_key = VerifyingKey::from_bytes(&bytes).map_err(|err| FleetWorldError::InvalidEndpointId {
            field,
            detail: format!("invalid Ed25519 public key point: {err}"),
        })?;
        if verifying_key.is_weak() {
            return Err(FleetWorldError::InvalidEndpointId {
                field,
                detail: "weak small-order Ed25519 public key is forbidden".to_string(),
            });
        }
        Ok(Self(value))
    }

    /// Construct from a verified `ed25519_dalek::VerifyingKey`.
    pub fn from_verifying_key(key: &VerifyingKey) -> Result<Self, FleetWorldError> {
        if key.is_weak() {
            return Err(FleetWorldError::InvalidEndpointId {
                field: "verifying_key",
                detail: "weak small-order Ed25519 public key is forbidden".to_string(),
            });
        }
        Ok(Self(hex::encode(key.as_bytes())))
    }

    /// Decode back into an `ed25519_dalek::VerifyingKey`.
    pub fn to_verifying_key(&self) -> Result<VerifyingKey, FleetWorldError> {
        let bytes = decode_ed25519_key_bytes("endpoint_id", &self.0)?;
        let key = VerifyingKey::from_bytes(&bytes).map_err(|err| FleetWorldError::InvalidEndpointId {
            field: "endpoint_id",
            detail: format!("invalid Ed25519 public key point: {err}"),
        })?;
        if key.is_weak() {
            return Err(FleetWorldError::InvalidEndpointId {
                field: "endpoint_id",
                detail: "weak small-order Ed25519 public key is forbidden".to_string(),
            });
        }
        Ok(key)
    }

    /// Return the canonical 64-lowercase-hex string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EndpointIdHex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Direct RFC1918 LAN IPv4 address (explicitly rejects Tailscale CGNAT `100.64.0.0/10`,
/// `0.0.0.0`, loopback, link-local, multicast, and public routed addresses).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LanIpv4(String);

impl LanIpv4 {
    /// Parse and strictly validate an RFC1918 direct-LAN IPv4 host address.
    pub fn parse(value: impl Into<String>) -> Result<Self, FleetWorldError> {
        let value = value.into();
        let addr = value.parse::<Ipv4Addr>().map_err(|_| FleetWorldError::NonRfc1918LanIpv4(value.clone()))?;
        validate_rfc1918_lan_ipv4(addr)?;
        Ok(Self(addr.to_string()))
    }

    /// Return the parsed `Ipv4Addr`.
    pub fn as_addr(&self) -> Result<Ipv4Addr, FleetWorldError> {
        self.0.parse::<Ipv4Addr>().map_err(|_| FleetWorldError::NonRfc1918LanIpv4(self.0.clone()))
    }

    /// Return the canonical dotted-quad string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LanIpv4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Returns true iff `addr` falls inside Carrier-Grade NAT / Tailscale `100.64.0.0/10`.
pub const fn is_tailscale_cgnat(addr: Ipv4Addr) -> bool {
    let octets = addr.octets();
    octets[0] == 100 && octets[1] >= 64 && octets[1] <= 127
}

/// Returns true iff `addr` is an RFC1918 private host IPv4 address (`10.0.0.0/8`,
/// `172.16.0.0/12`, or `192.168.0.0/16`) and not a network/broadcast boundary address.
pub const fn is_rfc1918_lan_host(addr: Ipv4Addr) -> bool {
    let [a, b, c, d] = addr.octets();
    if a == 10 {
        !(b == 0 && c == 0 && d == 0) && !(b == 255 && c == 255 && d == 255)
    } else if a == 172 && b >= 16 && b <= 31 {
        !(b == 16 && c == 0 && d == 0) && !(b == 31 && c == 255 && d == 255)
    } else if a == 192 && b == 168 {
        !(c == 0 && d == 0) && !(c == 255 && d == 255)
    } else {
        false
    }
}

/// Validate that `addr` is a direct RFC1918 LAN host IPv4 address, returning a distinct error
/// when a Tailscale CGNAT `100.64.0.0/10` address is supplied.
pub fn validate_rfc1918_lan_ipv4(addr: Ipv4Addr) -> Result<(), FleetWorldError> {
    if is_tailscale_cgnat(addr) {
        return Err(FleetWorldError::TailscaleCgnatForbidden(addr.to_string()));
    }
    if !is_rfc1918_lan_host(addr) {
        return Err(FleetWorldError::NonRfc1918LanIpv4(addr.to_string()));
    }
    Ok(())
}

/// Detached Ed25519 witness signature over a domain-separated canonical digest.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WitnessSignature {
    pub signer_id: String,
    pub signature_hex: String,
}

impl WitnessSignature {
    /// Sign `digest` under `domain` using `signing_key`.
    pub fn sign(
        domain: &str,
        signer_id: impl Into<String>,
        signing_key: &SigningKey,
        digest: &DigestRef,
    ) -> Result<Self, FleetWorldError> {
        let signer_id = signer_id.into();
        if signer_id.is_empty() {
            return Err(FleetWorldError::WitnessVerificationFailed("empty signer_id".to_string()));
        }
        let message = witness_signing_message(domain, &signer_id, digest)?;
        let signature = signing_key.sign(message.as_bytes());
        Ok(Self {
            signer_id,
            signature_hex: hex::encode(signature.to_bytes()),
        })
    }

    /// Strictly verify this witness signature (`VerifyingKey::verify_strict`, rejecting malleable
    /// non-canonical signatures) against `verifying_key` for `(domain, digest)`.
    pub fn verify_strict(
        &self,
        domain: &str,
        verifying_key: &VerifyingKey,
        digest: &DigestRef,
    ) -> Result<(), FleetWorldError> {
        if self.signature_hex.len() != HEX_LEN_64_BYTES
            || !self.signature_hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(FleetWorldError::WitnessVerificationFailed(format!(
                "malformed hex signature from signer `{}`",
                self.signer_id
            )));
        }
        let raw = hex::decode(&self.signature_hex).map_err(|err| {
            FleetWorldError::WitnessVerificationFailed(format!(
                "invalid hex signature from signer `{}`: {err}",
                self.signer_id
            ))
        })?;
        let sig_bytes: [u8; 64] = raw.try_into().map_err(|_| {
            FleetWorldError::WitnessVerificationFailed(format!(
                "invalid signature length from signer `{}`",
                self.signer_id
            ))
        })?;
        let signature = Signature::from_bytes(&sig_bytes);
        let message = witness_signing_message(domain, &self.signer_id, digest)?;
        verifying_key.verify_strict(message.as_bytes(), &signature).map_err(|err| {
            FleetWorldError::WitnessVerificationFailed(format!(
                "strict Ed25519 verification failed for signer `{}`: {err}",
                self.signer_id
            ))
        })
    }
}

fn witness_signing_message(domain: &str, signer_id: &str, digest: &DigestRef) -> Result<String, FleetWorldError> {
    let mut hasher = domain_hasher(domain)?;
    hash_str(&mut hasher, b"signer-id", signer_id)?;
    hash_str(&mut hasher, b"digest", digest.as_str())?;
    Ok(format!("{BLAKE3_PREFIX}{}", hasher.finish().to_hex()))
}

fn validate_blake3_str(field: &'static str, value: &str) -> Result<(), FleetWorldError> {
    let Some(hex_part) = value.strip_prefix(BLAKE3_PREFIX) else {
        return Err(FleetWorldError::InvalidDigest {
            field,
            detail: format!("expected `{BLAKE3_PREFIX}<64 lowercase hex>`, got `{value}`"),
        });
    };
    if hex_part.len() != HEX_LEN_32_BYTES
        || !hex_part.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(FleetWorldError::InvalidDigest {
            field,
            detail: format!("expected 64 lowercase hex characters after `{BLAKE3_PREFIX}`"),
        });
    }
    Ok(())
}

fn decode_ed25519_key_bytes(field: &'static str, value: &str) -> Result<[u8; 32], FleetWorldError> {
    if value.len() != HEX_LEN_32_BYTES
        || !value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(FleetWorldError::InvalidEndpointId {
            field,
            detail: "expected 64 lowercase hex characters (32-byte Ed25519 key)".to_string(),
        });
    }
    let decoded = hex::decode(value).map_err(|err| FleetWorldError::InvalidEndpointId {
        field,
        detail: err.to_string(),
    })?;
    decoded.try_into().map_err(|_| FleetWorldError::InvalidEndpointId {
        field,
        detail: "expected exactly 32 decoded key bytes".to_string(),
    })
}
