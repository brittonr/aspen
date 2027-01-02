//! Pure `#![no_std]` generic `actor://<namespace>/<key>` URI parser and issue vocabulary.
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const ACTOR_URI_SCHEME: &str = "actor://";
pub const MAX_ACTOR_NAMESPACE_BYTES: usize = 64;
pub const MAX_ACTOR_URI_KEY_BYTES: usize = 192;
pub const MAX_ACTOR_LOGICAL_REQUEST_ID_BYTES: usize = 192;

const ACTOR_URI_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-uri.v1";

/// Structured fail-closed issue returned by generic cluster actor mesh laws.
#[derive(Clone, Debug, serde::Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[octet::sealed_enum]
pub enum EntityFabricnetIssue {
    SchemaMismatch,
    MalformedActorUri,
    MalformedNamespace,
    MalformedKey,
    MalformedLogicalRequestId,
    MalformedNodeId,
    MalformedCommitReceiptRef,
    ZeroFenceComponent,
    ZeroAuthorityEpoch,
    UncommittedAdvisoryPlacement,
    PlacementNotFound,
    ConflictingCommittedPlacement,
    StalePlacementEpoch { expected: u64, actual: u64 },
    StaleIncarnation { expected: u64, actual: u64 },
    OwnerNodeMismatch { expected: String, actual: String },
    NonMonotonicFailoverFence,
    ActorUriMismatch,
    DedupPayloadConflict,
}

impl EntityFabricnetIssue {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::SchemaMismatch => "schema-mismatch",
            Self::MalformedActorUri => "malformed-actor-uri",
            Self::MalformedNamespace => "malformed-namespace",
            Self::MalformedKey => "malformed-key",
            Self::MalformedLogicalRequestId => "malformed-logical-request-id",
            Self::MalformedNodeId => "malformed-node-id",
            Self::MalformedCommitReceiptRef => "malformed-commit-receipt-ref",
            Self::ZeroFenceComponent => "zero-fence-component",
            Self::ZeroAuthorityEpoch => "zero-authority-epoch",
            Self::UncommittedAdvisoryPlacement => "uncommitted-advisory-placement",
            Self::PlacementNotFound => "placement-not-found",
            Self::ConflictingCommittedPlacement => "conflicting-committed-placement",
            Self::StalePlacementEpoch { .. } => "stale-placement-epoch",
            Self::StaleIncarnation { .. } => "stale-incarnation",
            Self::OwnerNodeMismatch { .. } => "owner-node-mismatch",
            Self::NonMonotonicFailoverFence => "non-monotonic-failover-fence",
            Self::ActorUriMismatch => "actor-uri-mismatch",
            Self::DedupPayloadConflict => "dedup-payload-conflict",
        }
    }
}

/// Named namespace and key parts for constructing a validated [`ActorUri`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EntityLocatorParts<'a> {
    pub namespace: &'a str,
    pub key: &'a str,
}

/// Validated generic `actor://<namespace>/<key>` URI addressing any admitted actor kind.
#[derive(Clone, Debug, serde::Deserialize, Eq, Ord, PartialEq, PartialOrd, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct EntityLocator {
    namespace: String,
    key: String,
}

impl EntityLocator {
    /// Parses and validates a canonical `actor://<namespace>/<key>` URI.
    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn parse(raw: &str) -> Result<Self, EntityFabricnetIssue> {
        let Some(rest) = raw.strip_prefix(ACTOR_URI_SCHEME) else {
            return Err(EntityFabricnetIssue::MalformedActorUri);
        };
        let Some((namespace, key)) = rest.split_once('/') else {
            return Err(EntityFabricnetIssue::MalformedActorUri);
        };
        Self::from_parts(EntityLocatorParts { namespace, key })
    }

    /// Validates and constructs an [`ActorUri`] from explicit namespace and key parts.
    pub fn from_parts(parts: EntityLocatorParts<'_>) -> Result<Self, EntityFabricnetIssue> {
        if !valid_entity_namespace(parts.namespace) {
            return Err(EntityFabricnetIssue::MalformedNamespace);
        }
        if !valid_entity_locator_key(parts.key) {
            return Err(EntityFabricnetIssue::MalformedKey);
        }
        Ok(Self {
            namespace: parts.namespace.to_string(),
            key: parts.key.to_string(),
        })
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    #[must_use]
    pub fn canonical_uri(&self) -> String {
        format!("{ACTOR_URI_SCHEME}{}/{}", self.namespace, self.key)
    }

    #[must_use]
    pub fn uri_ref(&self) -> String {
        let mut framed = crate::shared::FramedHasher::new(ACTOR_URI_IDENTITY_DOMAIN);
        framed.field("namespace").text(&self.namespace);
        framed.field("key").text(&self.key);
        framed.finish()
    }

    /// Projects this generic URI into an [`ActorKey`] under an admitted `namespace_ref`.
    pub fn to_actor_key(&self, namespace_ref: &str) -> Result<super::super::EntityKey, EntityFabricnetIssue> {
        if !crate::fabric::valid_blake3_ref(namespace_ref) {
            return Err(EntityFabricnetIssue::MalformedCommitReceiptRef);
        }
        Ok(super::super::EntityKey {
            schema: super::super::ACTOR_KEY_SCHEMA.to_string(),
            namespace_ref: namespace_ref.to_string(),
            actor_type: self.namespace.clone(),
            key: self.key.clone(),
        })
    }
}

fn valid_entity_namespace(namespace: &str) -> bool {
    !namespace.is_empty()
        && namespace.len() <= MAX_ACTOR_NAMESPACE_BYTES
        && namespace.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && !namespace.contains("..")
        && namespace
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_entity_locator_key(key: &str) -> bool {
    if key.is_empty() || key.len() > MAX_ACTOR_URI_KEY_BYTES {
        return false;
    }
    if !key
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/'))
    {
        return false;
    }
    key.split('/').all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}
