//! Validated domain newtypes for `molten-iroh-mesh-relay-v1`.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const FORBIDDEN_SCOPE_WILDCARDS: [&str; 4] = ["*", "all", "cluster-all", "global"];

fn parse_fabric_id(field: crate::shared::FieldTag, value: &str) -> Result<String, MeshRelayIssue> {
    validate_fabric_identifier(field, value)?;
    Ok(value.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClusterId(String);

impl ClusterId {
    pub fn new(value: &str) -> Result<Self, MeshRelayIssue> {
        parse_fabric_id(crate::shared::FieldTag("cluster-id"), value).map(Self)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberId(String);

impl MemberId {
    pub fn new(value: &str) -> Result<Self, MeshRelayIssue> {
        parse_fabric_id(crate::shared::FieldTag("member-id"), value).map(Self)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecipientScopeId(String);

impl RecipientScopeId {
    pub fn new(value: &str) -> Result<Self, MeshRelayIssue> {
        let lower = value.to_ascii_lowercase();
        if FORBIDDEN_SCOPE_WILDCARDS.iter().any(|word| lower == *word) {
            return Err(MeshRelayIssue::WildcardScopeProhibited);
        }
        validate_fabric_identifier(crate::shared::FieldTag("recipient-scope"), value)?;
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeKeyId(String);

impl ScopeKeyId {
    pub fn new(reference: &str) -> Result<Self, MeshRelayIssue> {
        if !crate::shared::is_canonical_blake3_ref(reference) {
            return Err(MeshRelayIssue::InvalidIdentifier("scope-key-id"));
        }
        Ok(Self(reference.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MembershipEpoch(core::num::NonZeroU64);

impl MembershipEpoch {
    pub fn new(epoch: u64) -> Result<Self, MeshRelayIssue> {
        core::num::NonZeroU64::new(epoch).map(Self).ok_or(MeshRelayIssue::ZeroBound("membership-epoch"))
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeKeyGeneration(core::num::NonZeroU64);

impl ScopeKeyGeneration {
    pub fn new(generation: u64) -> Result<Self, MeshRelayIssue> {
        core::num::NonZeroU64::new(generation)
            .map(Self)
            .ok_or(MeshRelayIssue::ZeroBound("scope-key-generation"))
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimestampMs(u64);

impl TimestampMs {
    pub const fn new(timestamp_ms: u64) -> Self {
        Self(timestamp_ms)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HintClockSkewMs(u64);

impl HintClockSkewMs {
    pub fn new(skew_ms: u64) -> Result<Self, MeshRelayIssue> {
        if skew_ms > MAX_HINT_CLOCK_SKEW_MS {
            return Err(MeshRelayIssue::BoundExceeded {
                field: "max-clock-skew-ms",
                actual: skew_ms,
                maximum: MAX_HINT_CLOCK_SKEW_MS,
            });
        }
        Ok(Self(skew_ms))
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HintTtlMs(core::num::NonZeroU64);

impl HintTtlMs {
    pub fn new(ttl_ms: u64) -> Result<Self, MeshRelayIssue> {
        let non_zero = core::num::NonZeroU64::new(ttl_ms).ok_or(MeshRelayIssue::ZeroBound("max-hint-ttl-ms"))?;
        if non_zero.get() > MAX_HINT_TTL_MS {
            return Err(MeshRelayIssue::BoundExceeded {
                field: "max-hint-ttl-ms",
                actual: non_zero.get(),
                maximum: MAX_HINT_TTL_MS,
            });
        }
        Ok(Self(non_zero))
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HintAddrLimit(core::num::NonZeroU32);

impl HintAddrLimit {
    pub fn new(max_addrs: u32) -> Result<Self, MeshRelayIssue> {
        let non_zero = core::num::NonZeroU32::new(max_addrs).ok_or(MeshRelayIssue::ZeroBound("max-hint-addrs"))?;
        if non_zero.get() > MAX_HINT_ADDRS {
            return Err(MeshRelayIssue::BoundExceeded {
                field: "max-hint-addrs",
                actual: u64::from(non_zero.get()),
                maximum: u64::from(MAX_HINT_ADDRS),
            });
        }
        Ok(Self(non_zero))
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperatorRelayUrl(String);

impl OperatorRelayUrl {
    pub fn parse(raw_url: &str) -> Result<Self, MeshRelayIssue> {
        validate_operator_relay_url(raw_url)?;
        Ok(Self(raw_url.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum HintAddress {
    DirectSocket(core::net::SocketAddr),
    AllowlistedRelay(OperatorRelayUrl),
}

fn validate_fabric_identifier(field: crate::shared::FieldTag, value: &str) -> Result<(), MeshRelayIssue> {
    if value.is_empty()
        || value.len() > crate::fabric_transport::MAX_TRANSPORT_TEXT_BYTES
        || !crate::fabric::valid_fabric_token(value)
    {
        return Err(MeshRelayIssue::InvalidIdentifier(field.0));
    }
    Ok(())
}
