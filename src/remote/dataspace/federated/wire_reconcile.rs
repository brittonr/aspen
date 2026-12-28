//! Wire encoding for range reconciliation summaries and signed anti-entropy digests.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use molten_dataspace_core::federated::AntiEntropyDigest;
use molten_dataspace_core::federated::RangeBound;
use molten_dataspace_core::federated::RangeBounds;
use molten_dataspace_core::federated::RangeSummary;
use molten_dataspace_core::federated::ReconcileKey;
use molten_dataspace_core::federated::SignedAntiEntropyDigest;
use serde::Deserialize;
use serde::Serialize;

/// Wire encoding of a [`RangeBound`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireRangeBound {
    Unbounded,
    Included {
        namespace: String,
        origin_node: String,
        facet_id: String,
        value_ref: String,
    },
    Excluded {
        namespace: String,
        origin_node: String,
        facet_id: String,
        value_ref: String,
    },
}

impl WireRangeBound {
    pub fn from_core(bound: &RangeBound) -> Self {
        match bound {
            RangeBound::Unbounded => Self::Unbounded,
            RangeBound::Included(k) => Self::Included {
                namespace: k.namespace.clone(),
                origin_node: k.origin_node.clone(),
                facet_id: k.facet_id.clone(),
                value_ref: k.value_ref.clone(),
            },
            RangeBound::Excluded(k) => Self::Excluded {
                namespace: k.namespace.clone(),
                origin_node: k.origin_node.clone(),
                facet_id: k.facet_id.clone(),
                value_ref: k.value_ref.clone(),
            },
        }
    }

    pub fn into_core(self) -> RangeBound {
        match self {
            Self::Unbounded => RangeBound::Unbounded,
            Self::Included {
                namespace,
                origin_node,
                facet_id,
                value_ref,
            } => RangeBound::Included(ReconcileKey {
                namespace,
                origin_node,
                facet_id,
                value_ref,
            }),
            Self::Excluded {
                namespace,
                origin_node,
                facet_id,
                value_ref,
            } => RangeBound::Excluded(ReconcileKey {
                namespace,
                origin_node,
                facet_id,
                value_ref,
            }),
        }
    }
}

/// Wire encoding of [`RangeBounds`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRangeBounds {
    pub start: WireRangeBound,
    pub end: WireRangeBound,
}

/// Wire encoding of [`RangeSummary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRangeSummary {
    pub bounds: WireRangeBounds,
    pub count: usize,
    pub fingerprint: String,
}

impl WireRangeSummary {
    pub fn from_core(summary: &RangeSummary) -> Self {
        Self {
            bounds: WireRangeBounds {
                start: WireRangeBound::from_core(&summary.bounds.start),
                end: WireRangeBound::from_core(&summary.bounds.end),
            },
            count: summary.count,
            fingerprint: summary.fingerprint.clone(),
        }
    }

    pub fn into_core(self) -> RangeSummary {
        RangeSummary {
            bounds: RangeBounds {
                start: self.bounds.start.into_core(),
                end: self.bounds.end.into_core(),
            },
            count: self.count,
            fingerprint: self.fingerprint,
        }
    }
}

/// Wire encoding of [`SignedAntiEntropyDigest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSignedDigest {
    pub origin_node: String,
    pub logical_tick: u64,
    pub assertion_count: usize,
    pub tombstone_count: usize,
    pub root_fingerprint: String,
    pub tombstones_fingerprint: String,
    pub fences_fingerprint: String,
    pub signer_key_id: String,
    pub signature: Vec<u8>,
}

impl WireSignedDigest {
    pub fn from_core(signed: &SignedAntiEntropyDigest) -> Self {
        Self {
            origin_node: signed.digest.origin_node.clone(),
            logical_tick: signed.digest.logical_tick,
            assertion_count: signed.digest.assertion_count,
            tombstone_count: signed.digest.tombstone_count,
            root_fingerprint: signed.digest.root_fingerprint.clone(),
            tombstones_fingerprint: signed.digest.tombstones_fingerprint.clone(),
            fences_fingerprint: signed.digest.fences_fingerprint.clone(),
            signer_key_id: signed.signer_key_id.clone(),
            signature: signed.signature.clone(),
        }
    }

    pub fn into_core(self) -> SignedAntiEntropyDigest {
        SignedAntiEntropyDigest {
            digest: AntiEntropyDigest {
                origin_node: self.origin_node,
                logical_tick: self.logical_tick,
                assertion_count: self.assertion_count,
                tombstone_count: self.tombstone_count,
                root_fingerprint: self.root_fingerprint,
                tombstones_fingerprint: self.tombstones_fingerprint,
                fences_fingerprint: self.fences_fingerprint,
            },
            signer_key_id: self.signer_key_id,
            signature: self.signature,
        }
    }
}
