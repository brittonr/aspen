//! Workload-neutral Continuity namespace descriptors, `onix.mesh.aspen.assertion.v1` schema-ref
//! allowlist, and strict canonical packed Preserves preflight (`#![no_std]` + `alloc`).

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod rules;
pub use self::rules::*;

/// Canonical schema ref covering the four Continuity & Workspace assertion record families.
pub const CONTINUITY_ASSERTION_SCHEMA_REF: &str = "onix.mesh.aspen.assertion.v1";

pub const MAX_CONTINUITY_ASSERTION_BYTES: u64 = 65_536;
pub const MAX_CONTINUITY_ASSERTION_DEPTH: u64 = 16;
pub const MAX_CONTINUITY_ASSERTION_NODES: u64 = 2_048;
pub const MAX_CONTINUITY_ASSERTION_ITEMS: u64 = 256;
pub const MAX_CONTINUITY_NAMESPACES: usize = 64;
pub const MAX_CONTINUITY_AUTHORITY_NODES: usize = 32;
pub const MAX_CONTINUITY_GRANTS: usize = 512;
pub const MAX_CONTINUITY_SESSION_FENCES: usize = 1_024;
pub const MAX_CONTINUITY_REVOKED_CAPABILITIES: usize = 4_096;
pub const MAX_CONTINUITY_LEASE_TTL_TICKS: u64 = 86_400;
pub const MAX_CONTINUITY_GRANT_TTL_TICKS: u64 = MAX_CONTINUITY_LEASE_TTL_TICKS;

/// Closed set of workload-neutral Continuity assertion record labels admitted by Aspen.
///
/// Aspen validates ONLY the top-level symbol label and canonical Preserves shape bounds; it never
/// parses clipboard MIME payloads, compositor window geometry, Wayland surfaces, or UI internals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ContinuityAssertionKind {
    ClipboardAssertion,
    ConvergenceAssertion,
    WorkspaceContinuityAssertion,
    LeaseRequestAssertion,
}

impl ContinuityAssertionKind {
    pub const ALL: [Self; 4] = [
        Self::ClipboardAssertion,
        Self::ConvergenceAssertion,
        Self::WorkspaceContinuityAssertion,
        Self::LeaseRequestAssertion,
    ];

    pub const fn record_label(self) -> &'static str {
        match self {
            Self::ClipboardAssertion => "ClipboardAssertion",
            Self::ConvergenceAssertion => "ConvergenceAssertion",
            Self::WorkspaceContinuityAssertion => "WorkspaceContinuityAssertion",
            Self::LeaseRequestAssertion => "LeaseRequestAssertion",
        }
    }

    pub fn from_record_label(label: &str) -> Option<Self> {
        match label {
            "ClipboardAssertion" => Some(Self::ClipboardAssertion),
            "ConvergenceAssertion" => Some(Self::ConvergenceAssertion),
            "WorkspaceContinuityAssertion" => Some(Self::WorkspaceContinuityAssertion),
            "LeaseRequestAssertion" => Some(Self::LeaseRequestAssertion),
            _ => None,
        }
    }
}

/// Canonical packed Preserves shape ceilings enforced per Continuity namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinuityShapeBounds {
    pub max_bytes: u64,
    pub max_depth: u64,
    pub max_nodes: u64,
    pub max_container_items: u64,
}

impl Default for ContinuityShapeBounds {
    fn default() -> Self {
        Self {
            max_bytes: MAX_CONTINUITY_ASSERTION_BYTES,
            max_depth: MAX_CONTINUITY_ASSERTION_DEPTH,
            max_nodes: MAX_CONTINUITY_ASSERTION_NODES,
            max_container_items: MAX_CONTINUITY_ASSERTION_ITEMS,
        }
    }
}

impl ContinuityShapeBounds {
    pub const fn clamped(self) -> Self {
        Self {
            max_bytes: clamp_nonzero(self.max_bytes, MAX_CONTINUITY_ASSERTION_BYTES),
            max_depth: clamp_nonzero(self.max_depth, MAX_CONTINUITY_ASSERTION_DEPTH),
            max_nodes: clamp_nonzero(self.max_nodes, MAX_CONTINUITY_ASSERTION_NODES),
            max_container_items: clamp_nonzero(self.max_container_items, MAX_CONTINUITY_ASSERTION_ITEMS),
        }
    }

    pub const fn decode_limits(self) -> molten_preserves_core::reader::DecodeLimits {
        let clamped = self.clamped();
        molten_preserves_core::reader::DecodeLimits {
            max_bytes: clamped.max_bytes,
            max_depth: clamped.max_depth,
            max_nodes: clamped.max_nodes,
            max_container_items: clamped.max_container_items,
        }
    }
}

const fn clamp_nonzero(value: u64, ceiling: u64) -> u64 {
    if value == 0 || value > ceiling { ceiling } else { value }
}

/// Workload-neutral Continuity dataspace namespace descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityNamespaceDescriptor {
    pub namespace_id: String,
    pub owning_extension: String,
    pub active_generation: u64,
    pub capability_scope: String,
    pub authority_nodes: alloc::collections::BTreeSet<String>,
    pub allowed_schema_refs: alloc::collections::BTreeSet<String>,
    pub allowed_record_kinds: alloc::collections::BTreeSet<ContinuityAssertionKind>,
    pub shape_bounds: ContinuityShapeBounds,
    pub max_lease_ttl_ticks: u64,
}

impl ContinuityNamespaceDescriptor {
    /// Builds a standard Continuity namespace allowing `onix.mesh.aspen.assertion.v1` and all four
    /// canonical Continuity assertion families under bounded packed Preserves ceilings.
    pub fn standard(
        namespace_id: impl Into<String>,
        owning_extension: impl Into<String>,
        active_generation: u64,
        capability_scope: impl Into<String>,
        max_lease_ttl_ticks: u64,
    ) -> Self {
        let mut allowed_schema_refs = alloc::collections::BTreeSet::new();
        allowed_schema_refs.insert(CONTINUITY_ASSERTION_SCHEMA_REF.to_string());
        Self {
            namespace_id: namespace_id.into(),
            owning_extension: owning_extension.into(),
            active_generation,
            capability_scope: capability_scope.into(),
            authority_nodes: alloc::collections::BTreeSet::new(),
            allowed_schema_refs,
            allowed_record_kinds: ContinuityAssertionKind::ALL.into_iter().collect(),
            shape_bounds: ContinuityShapeBounds::default(),
            max_lease_ttl_ticks,
        }
    }

    /// Registers an explicitly admitted revocation authority node for this namespace.
    pub fn with_authority_node(mut self, authority_node: impl Into<String>) -> Self {
        self.authority_nodes.insert(authority_node.into());
        self
    }
}

/// Explicit per-peer namespace capability grant with finite bounded lifetime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityPeerGrant {
    pub peer_node: String,
    pub owner_session: String,
    pub namespace_id: String,
    pub capability_id: String,
    pub allowed_schema_refs: alloc::collections::BTreeSet<String>,
    pub allowed_record_kinds: alloc::collections::BTreeSet<ContinuityAssertionKind>,
    pub can_assert: bool,
    pub can_observe: bool,
    pub can_query_lens: bool,
    pub can_revoke: bool,
    pub expires_tick: u64,
}

impl ContinuityPeerGrant {
    pub fn standard(
        peer_node: impl Into<String>,
        owner_session: impl Into<String>,
        namespace_id: impl Into<String>,
        capability_id: impl Into<String>,
        expires_tick: u64,
    ) -> Self {
        let mut allowed_schema_refs = alloc::collections::BTreeSet::new();
        allowed_schema_refs.insert(CONTINUITY_ASSERTION_SCHEMA_REF.to_string());
        Self {
            peer_node: peer_node.into(),
            owner_session: owner_session.into(),
            namespace_id: namespace_id.into(),
            capability_id: capability_id.into(),
            allowed_schema_refs,
            allowed_record_kinds: ContinuityAssertionKind::ALL.into_iter().collect(),
            can_assert: true,
            can_observe: true,
            can_query_lens: true,
            can_revoke: false,
            expires_tick,
        }
    }
}

/// Lease-fenced Continuity assertion envelope carrying canonical packed Preserves bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityAssertionEnvelope {
    pub namespace_id: String,
    pub schema_ref: String,
    pub origin_node: String,
    pub owner_session: String,
    pub service_generation: u64,
    pub lease_epoch: u64,
    pub lease_expires_tick: u64,
    pub capability_id: String,
    pub packed_bytes: Vec<u8>,
}

/// Validated Continuity assertion ready for replica admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedContinuityAssertion {
    pub kind: ContinuityAssertionKind,
    pub value: crate::datum::RuntimeValue,
}
