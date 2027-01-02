//! Workload-neutral Continuity namespace descriptors, `onix.mesh.aspen.assertion.v1` schema-ref
//! allowlist, and strict canonical packed Preserves preflight (`#![no_std]` + `alloc`).

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod limits;
mod rules;
pub use self::limits::*;
pub use self::rules::*;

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
            max_bytes: clamp_nonzero(ClampBound {
                value: self.max_bytes,
                ceiling: MAX_CONTINUITY_ASSERTION_BYTES,
            }),
            max_depth: clamp_nonzero(ClampBound {
                value: self.max_depth,
                ceiling: MAX_CONTINUITY_ASSERTION_DEPTH,
            }),
            max_nodes: clamp_nonzero(ClampBound {
                value: self.max_nodes,
                ceiling: MAX_CONTINUITY_ASSERTION_NODES,
            }),
            max_container_items: clamp_nonzero(ClampBound {
                value: self.max_container_items,
                ceiling: MAX_CONTINUITY_ASSERTION_ITEMS,
            }),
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

struct ClampBound {
    value: u64,
    ceiling: u64,
}

const fn clamp_nonzero(bound: ClampBound) -> u64 {
    if bound.value == 0 || bound.value > bound.ceiling {
        bound.ceiling
    } else {
        bound.value
    }
}

/// Inputs for constructing a standard Continuity namespace descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandardNamespaceInput<'a> {
    pub namespace_id: &'a str,
    pub owning_extension: &'a str,
    pub active_generation: u64,
    pub capability_scope: &'a str,
    pub max_lease_ttl_ticks: u64,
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
    pub fn standard(input: StandardNamespaceInput<'_>) -> Self {
        let mut allowed_schema_refs = alloc::collections::BTreeSet::new();
        allowed_schema_refs.insert(CONTINUITY_ASSERTION_SCHEMA_REF.to_string());
        Self {
            namespace_id: input.namespace_id.to_string(),
            owning_extension: input.owning_extension.to_string(),
            active_generation: input.active_generation,
            capability_scope: input.capability_scope.to_string(),
            authority_nodes: alloc::collections::BTreeSet::new(),
            allowed_schema_refs,
            allowed_record_kinds: ContinuityAssertionKind::ALL.into_iter().collect(),
            shape_bounds: ContinuityShapeBounds::default(),
            max_lease_ttl_ticks: input.max_lease_ttl_ticks,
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
