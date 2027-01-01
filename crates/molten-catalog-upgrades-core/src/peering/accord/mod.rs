//! Peer bootstrap negotiation: bootstrap inputs, handshakes, agreements, and bootstrap receipts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod choose;
mod decode;
mod encode;
mod rules;
mod scan;

pub use choose::*;
pub use decode::*;
pub use encode::*;
use molten_preserves_core::model::*;

/// The most joins a remote handshake may request, and so the most admitted or denied joins.
const MAX_PEER_JOIN_REQUESTS: usize = 256;
const _: () = assert!(MAX_PEER_JOIN_REQUESTS > 0);

mod shapes {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BootstrapInput {
        pub kind: String,
        pub peer: String,
        pub endpoint_id: String,
        pub provenance_ref: String,
        pub policy_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FeatureVector {
        pub runtime_versions: Vec<String>,
        pub registry_protocols: Vec<String>,
        pub schema_identities: Vec<String>,
        pub preserves_boundaries: Vec<String>,
        pub handler_profiles: Vec<String>,
        pub transports: Vec<String>,
        pub replay: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CapabilityOffer {
        pub capability: String,
        pub scope: String,
        pub attenuation: String,
        pub expires_at: Option<u64>,
        pub policy_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct JoinRequest {
        pub kind: String,
        pub target: String,
        pub required_capability: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ResourceLimits {
        pub max_inflight: u64,
        pub max_bytes: u64,
        pub max_topics: u64,
        pub max_jobs: u64,
    }
}

pub use self::shapes::*;

/// A parsed `peer-handshake-v1` record; `value` is the record it was parsed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakeRecord<V = PackedValue> {
    pub handshake_ref: String,
    pub node_id: String,
    pub identity_ref: String,
    pub endpoint_id: String,
    pub molten_version: String,
    pub features: FeatureVector,
    pub requested_joins: Vec<JoinRequest>,
    pub capability_offers: Vec<CapabilityOffer>,
    pub resource_limits: ResourceLimits,
    pub policy_refs: Vec<String>,
    pub receipt_refs: Vec<String>,
    pub value: V,
}

impl<V> HandshakeRecord<V> {
    /// The same handshake carrying `convert(value)`.
    pub fn try_map_value<W, E>(self, convert: impl FnOnce(V) -> Result<W, E>) -> Result<HandshakeRecord<W>, E> {
        Ok(HandshakeRecord {
            value: convert(self.value)?,
            handshake_ref: self.handshake_ref,
            node_id: self.node_id,
            identity_ref: self.identity_ref,
            endpoint_id: self.endpoint_id,
            molten_version: self.molten_version,
            features: self.features,
            requested_joins: self.requested_joins,
            capability_offers: self.capability_offers,
            resource_limits: self.resource_limits,
            policy_refs: self.policy_refs,
            receipt_refs: self.receipt_refs,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NegotiationPolicy {
    pub mandatory_runtime: String,
    pub mandatory_schema_identity: String,
    pub mandatory_preserves_boundary: String,
    pub allow_security_downgrade: bool,
    pub max_inflight: u64,
    pub max_bytes: u64,
    pub max_topics: u64,
    pub max_jobs: u64,
}

impl Default for NegotiationPolicy {
    fn default() -> Self {
        Self {
            mandatory_runtime: "molten-runtime-v1".to_string(),
            mandatory_schema_identity: "schema-identity-v1".to_string(),
            mandatory_preserves_boundary: "preserves-boundary-v1".to_string(),
            allow_security_downgrade: false,
            max_inflight: 64,
            max_bytes: 1_048_576,
            max_topics: 8,
            max_jobs: 4,
        }
    }
}

/// A negotiated `peer-agreement-v1` (`value`) and its `peer-bootstrap-receipt-v1`
/// (`receipt_value`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerAgreement<V = PackedValue> {
    pub agreement_ref: String,
    pub decision: String,
    pub local_handshake_ref: String,
    pub remote_handshake_ref: String,
    pub selected_features: FeatureVector,
    pub admitted_joins: Vec<JoinRequest>,
    pub denied_joins: Vec<JoinRequest>,
    pub accepted_capabilities: Vec<CapabilityOffer>,
    pub resource_limits: ResourceLimits,
    pub receipt_ref: String,
    pub receipt_value: V,
    pub value: V,
}

impl<V> PeerAgreement<V> {
    /// The same agreement carrying `convert` of its agreement and receipt values.
    pub fn try_map_value<W, E>(self, mut convert: impl FnMut(V) -> Result<W, E>) -> Result<PeerAgreement<W>, E> {
        Ok(PeerAgreement {
            receipt_value: convert(self.receipt_value)?,
            value: convert(self.value)?,
            agreement_ref: self.agreement_ref,
            decision: self.decision,
            local_handshake_ref: self.local_handshake_ref,
            remote_handshake_ref: self.remote_handshake_ref,
            selected_features: self.selected_features,
            admitted_joins: self.admitted_joins,
            denied_joins: self.denied_joins,
            accepted_capabilities: self.accepted_capabilities,
            resource_limits: self.resource_limits,
            receipt_ref: self.receipt_ref,
        })
    }
}

pub struct HandshakeValueInput<'a> {
    pub node_id: &'a str,
    pub identity_ref: &'a str,
    pub endpoint_id: &'a str,
    pub molten_version: &'a str,
    pub features: &'a FeatureVector,
    pub requested_joins: &'a [JoinRequest],
    pub capability_offers: &'a [CapabilityOffer],
    pub resource_limits: &'a ResourceLimits,
    pub policy_refs: &'a [String],
    pub receipt_refs: &'a [String],
}

pub struct ReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub local_handshake_ref: &'a str,
    pub remote_handshake_ref: &'a str,
    pub agreement_ref: Option<&'a str>,
    pub admitted_joins: &'a [JoinRequest],
    pub denied_joins: &'a [JoinRequest],
    pub diagnostics: &'a [String],
}
