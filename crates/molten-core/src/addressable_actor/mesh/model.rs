//! Pure `#![no_std]` placement, incarnation fence, and retry deduplication models.
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const ACTOR_DEDUP_KEY_SCHEMA: &str = "molten.addressable-actor.invocation-dedup-key.v1";
pub const ACTOR_CLUSTER_PLACEMENT_SCHEMA: &str = "molten.addressable-actor.cluster-placement.v1";

const ACTOR_DEDUP_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-invocation-dedup.v1";

/// Monotonic `(placement_epoch, incarnation_id)` fencing tuple for one actor incarnation.
#[derive(
    Clone,
    Copy,
    Debug,
    serde::Deserialize,
    Eq,
    Ord,
    PartialEq,
    PartialOrd,
    serde::Serialize
)]
#[serde(deny_unknown_fields)]
pub struct EntityIncarnationFence {
    pub placement_epoch: u64,
    pub incarnation_id: u64,
}

impl EntityIncarnationFence {
    pub const fn is_valid(self) -> bool {
        self.placement_epoch > 0 && self.incarnation_id > 0
    }

    pub const fn next_rewake(self) -> Option<Self> {
        let Some(incarnation_id) = self.incarnation_id.checked_add(1) else {
            return None;
        };
        Some(Self {
            placement_epoch: self.placement_epoch,
            incarnation_id,
        })
    }

    pub const fn next_failover(self) -> Option<Self> {
        let Some(placement_epoch) = self.placement_epoch.checked_add(1) else {
            return None;
        };
        let Some(incarnation_id) = self.incarnation_id.checked_add(1) else {
            return None;
        };
        Some(Self {
            placement_epoch,
            incarnation_id,
        })
    }

    pub const fn supersedes_for_failover(self, previous: Self) -> bool {
        self.placement_epoch > previous.placement_epoch && self.incarnation_id > previous.incarnation_id
    }

    pub const fn supersedes_for_rewake(self, previous: Self) -> bool {
        self.placement_epoch >= previous.placement_epoch && self.incarnation_id > previous.incarnation_id
    }
}

/// Authority provenance distinguishing uncommitted advisory observations from Raft commits.
#[derive(Clone, Debug, serde::Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[octet::sealed_enum]
pub enum EntityPlacementAuthority {
    AdvisoryUncommitted {
        source_node_id: String,
        observed_epoch_hint: u64,
    },
    CommittedRaft {
        membership_epoch: u64,
        raft_term: u64,
        raft_log_index: u64,
        commit_receipt_ref: String,
    },
}

/// Placement record binding a generic [`ActorUri`] to an owner node and incarnation fence.
#[derive(Clone, Debug, serde::Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct CommittedEntityPlacement {
    pub schema: String,
    pub actor_uri: super::uri::EntityLocator,
    pub owner_node: String,
    pub fence: EntityIncarnationFence,
    pub authority: EntityPlacementAuthority,
}

/// Deterministic retry-deduplication key independent of owner node or placement epoch.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
#[derive(Clone, Debug, serde::Deserialize, Eq, Ord, PartialEq, PartialOrd, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct EntityInvocationDedupKey {
    pub schema: String,
    pub actor_uri: String,
    pub logical_request_id: String,
    pub payload_ref: String,
    pub dedup_ref: String,
}

impl EntityInvocationDedupKey {
    /// Derives a canonical deduplication key from `(actor_uri, logical_request_id, payload)`.
    pub fn derive(
        actor_uri: &super::uri::EntityLocator,
        logical_request_id: &str,
        payload: &[u8],
    ) -> Result<Self, super::uri::EntityFabricnetIssue> {
        if !crate::fabric::valid_fabric_token(logical_request_id)
            || logical_request_id.len() > super::uri::MAX_ACTOR_LOGICAL_REQUEST_ID_BYTES
        {
            return Err(super::uri::EntityFabricnetIssue::MalformedLogicalRequestId);
        }
        let canonical_uri = actor_uri.canonical_uri();
        let payload_ref = format!("blake3:{}", blake3::hash(payload).to_hex());
        let mut framed = crate::shared::FramedHasher::new(ACTOR_DEDUP_IDENTITY_DOMAIN);
        framed.field("schema").text(ACTOR_DEDUP_KEY_SCHEMA);
        framed.field("actor-uri").text(&canonical_uri);
        framed.field("logical-request-id").text(logical_request_id);
        framed.field("payload-ref").text(&payload_ref);
        let dedup_ref = framed.finish();
        debug_assert!(crate::fabric::valid_blake3_ref(&payload_ref));
        debug_assert!(crate::fabric::valid_blake3_ref(&dedup_ref));
        Ok(Self {
            schema: ACTOR_DEDUP_KEY_SCHEMA.to_string(),
            actor_uri: canonical_uri,
            logical_request_id: logical_request_id.to_string(),
            payload_ref,
            dedup_ref,
        })
    }
}

/// Comparison bundle for classifying an incoming invocation against a committed dedup key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DedupComparison<'a> {
    pub committed: &'a EntityInvocationDedupKey,
    pub incoming: &'a EntityInvocationDedupKey,
}

/// Deterministic deduplication classification for an incoming logical invocation.
#[derive(Clone, Copy, Debug, serde::Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntityDedupVerdict {
    ExactReplay,
    PayloadConflict,
    Distinct,
}

/// Canonical outcome classification for location-transparent cluster actor invocations.
#[derive(Clone, Copy, Debug, serde::Deserialize, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntityInvocationOutcomeClass {
    Committed,
    DeduplicatedReplay,
    UncertainPostEffect,
    Denied,
}

/// Named previous/next placements for validating a fenced failover transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FailoverFenceTransition<'a> {
    pub previous: &'a CommittedEntityPlacement,
    pub next: &'a CommittedEntityPlacement,
}
