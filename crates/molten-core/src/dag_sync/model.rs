use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod bounds {
    pub const MAX_DAG_NODES: usize = 4_096;
    pub const MAX_DAG_EDGES: usize = 16_384;
    pub const MAX_DAG_ROOTS: usize = 64;
    pub const MAX_DAG_DEPTH: usize = 256;
    pub const MAX_DAG_BYTES: u64 = 1_073_741_824;
    pub const MAX_DAG_STEPS: usize = 65_536;
    pub const MAX_DAG_PEERS: usize = 64;
    pub const MAX_DAG_DOMAIN_BYTES: usize = 128;

    pub const DAG_SYNC_NON_CLAIMS: &[&str] = &[
        "verified receipt does not grant install or execution authority",
        "graph completion does not grant merge or publication authority",
        "content receipt does not prove provenance or application correctness",
        "peer assignment does not prove peer trust or availability",
        "local completion does not prove global convergence",
        "DAG synchronization does not own domain conflict semantics",
    ];
}

// r[impl molten.dag_sync.model]
mod topology {
    use super::super::*;
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum GraphEdgeKind {
        Child,
        Dependency,
        Reference,
    }

    impl GraphEdgeKind {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Child => "child",
                Self::Dependency => "dependency",
                Self::Reference => "reference",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct GraphEdge {
        pub kind: GraphEdgeKind,
        pub target: DagNodeRef,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct GraphNode {
        pub node_ref: DagNodeRef,
        pub schema_ref: DagSchemaRef,
        pub payload_ref: Option<DagContentRef>,
        pub encoded_bytes: u64,
        pub edges: Vec<GraphEdge>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct GraphRoot {
        pub root_ref: DagRootRef,
        pub domain: String,
        pub node_ref: DagNodeRef,
        pub schema_ref: DagSchemaRef,
    }

    impl GraphRoot {
        pub fn validate_domain(&self) -> Result<(), GraphPointerError> {
            if self.domain.is_empty()
                || self.domain.len() > MAX_DAG_DOMAIN_BYTES
                || self.domain.chars().any(char::is_control)
            {
                return Err(GraphPointerError::InvalidDomain);
            }
            Ok(())
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PullGraph {
        pub roots: Vec<GraphRoot>,
        pub nodes: Vec<GraphNode>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct GraphBounds {
        pub max_nodes: usize,
        pub max_edges: usize,
        pub max_roots: usize,
        pub max_depth: usize,
        pub max_bytes: u64,
        pub max_steps: usize,
        pub max_peers: usize,
    }

    impl Default for GraphBounds {
        fn default() -> Self {
            Self {
                max_nodes: MAX_DAG_NODES,
                max_edges: MAX_DAG_EDGES,
                max_roots: MAX_DAG_ROOTS,
                max_depth: MAX_DAG_DEPTH,
                max_bytes: MAX_DAG_BYTES,
                max_steps: MAX_DAG_STEPS,
                max_peers: MAX_DAG_PEERS,
            }
        }
    }
}

// r[impl molten.dag_sync.strategy_profiles]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GraphPullStrategy {
    Full,
    StemFirst,
    LeafOnly,
    Resumable,
    PeerPartitioned,
}

impl GraphPullStrategy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::StemFirst => "stem-first",
            Self::LeafOnly => "leaf-only",
            Self::Resumable => "resumable",
            Self::PeerPartitioned => "peer-partitioned",
        }
    }
}

// r[impl molten.dag_sync.content_adapter_boundary]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum GraphObjectRef {
    Node(DagNodeRef),
    Content(DagContentRef),
}

impl GraphObjectRef {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Node(reference) => reference.as_str(),
            Self::Content(reference) => reference.as_str(),
        }
    }

    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Node(_) => "node",
            Self::Content(_) => "content",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GraphInventory {
    pub available: Vec<GraphObjectRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphPullProgress {
    pub epoch_ref: DagEpochRef,
    pub generation: u64,
    pub strategy: GraphPullStrategy,
    pub policy_ref: DagPolicyRef,
    pub root_refs: Vec<DagRootRef>,
    pub schema_refs: Vec<DagSchemaRef>,
    pub peers: Vec<GraphPeerId>,
    pub verified: Vec<GraphObjectRef>,
    pub steps_completed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphPullRequest {
    pub root_refs: Vec<DagRootRef>,
    pub strategy: GraphPullStrategy,
    pub inventory: GraphInventory,
    pub progress: Option<GraphPullProgress>,
    pub peers: Vec<GraphPeerId>,
    pub epoch_ref: DagEpochRef,
    pub generation: u64,
    pub policy_ref: DagPolicyRef,
    pub bounds: GraphBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphFetchRequest {
    pub object_ref: GraphObjectRef,
    pub assigned_peer: Option<GraphPeerId>,
    pub sequence: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphPullPlan {
    pub plan_ref: DagPlanRef,
    pub epoch_ref: DagEpochRef,
    pub generation: u64,
    pub strategy: GraphPullStrategy,
    pub roots: Vec<DagRootRef>,
    pub schema_refs: Vec<DagSchemaRef>,
    pub peers: Vec<GraphPeerId>,
    pub topological_nodes: Vec<DagNodeRef>,
    pub missing: Vec<GraphObjectRef>,
    pub requests: Vec<GraphFetchRequest>,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphResponseObservation {
    pub epoch_ref: DagEpochRef,
    pub generation: u64,
    pub object_ref: GraphObjectRef,
    pub assigned_peer: Option<GraphPeerId>,
    pub identity_verified: bool,
    pub authorization_admitted: bool,
    pub encoded_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GraphPullDecision {
    Complete,
    Partial,
    Denied,
}

impl GraphPullDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphPullReceipt {
    pub decision: GraphPullDecision,
    pub plan_ref: Option<DagPlanRef>,
    pub epoch_ref: DagEpochRef,
    pub generation: u64,
    pub strategy: GraphPullStrategy,
    pub requested: usize,
    pub verified: usize,
    pub missing: Vec<GraphObjectRef>,
    pub issues: Vec<GraphPullError>,
    pub non_claims: Vec<String>,
}

// r[impl molten.dag_sync.domain_boundary]

pub use bounds::*;
pub use topology::*;
