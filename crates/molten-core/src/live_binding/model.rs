#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod pins {
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct SourcePinObservation {
        pub artifact_binding_source: String,
        pub artifact_binding_revision: String,
        pub kamacite_source: String,
        pub kamacite_revision: String,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct SourcePinReport {
        pub artifact_binding_exact: bool,
        pub kamacite_exact: bool,
        pub release_eligible: bool,
    }
}
pub use pins::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductGateFacts {
    pub target_loaded: bool,
    pub target_verified: bool,
    pub product_compatible: bool,
    pub migration_required: bool,
    pub migration_satisfied: bool,
    pub authority_admitted: bool,
    pub policy_admitted: bool,
    pub provenance_admitted: bool,
    pub resource_admitted: bool,
    pub lifecycle_admitted: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CutoverRequest {
    pub transition: artifact_binding_core::TransitionRequest,
    pub gates: ProductGateFacts,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CutoverPlan {
    pub shared_plan: artifact_binding_core::TransitionPlan,
    pub publication_authorized: bool,
    pub non_claims: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitBoundary {
    Request,
    Turn,
    CallbackPass,
    Job,
    ProtocolSession,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArtifactDependencyClosure {
    pub artifact: artifact_binding_core::ArtifactId,
    pub dependencies: Vec<artifact_binding_core::ArtifactId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitResolutionInput {
    pub boundary: UnitBoundary,
    pub request: artifact_binding_core::ResolutionRequest,
    pub snapshot: Option<artifact_binding_core::BindingSnapshot>,
    pub closures: Vec<ArtifactDependencyClosure>,
    pub nested_lookup: bool,
    pub nested_late_binding_declared: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitResolution {
    pub boundary: UnitBoundary,
    pub shared_resolution: artifact_binding_core::Resolution,
    pub pinned_dependencies: Vec<artifact_binding_core::ArtifactId>,
    pub nested_lookup_authorized: bool,
    pub non_claims: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SystemExtensionCallbackInput {
    pub profile: String,
    pub resolution: UnitResolutionInput,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RootInventoryInput {
    pub profile: String,
    pub snapshot: artifact_binding_core::SnapshotId,
    pub generation: artifact_binding_core::GenerationId,
    pub instrumented: bool,
    pub roots: Vec<artifact_binding_core::GraphRoot>,
    pub edges: Vec<artifact_binding_core::GraphEdge>,
    pub class_completeness: Vec<artifact_binding_core::RootClassCompleteness>,
    pub edge_inventory_complete: bool,
    pub attribution_inventory_complete: bool,
    pub attributions: Vec<artifact_binding_core::ArtifactAttribution>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetirementReport {
    pub profile: String,
    pub snapshot: artifact_binding_core::SnapshotId,
    pub decision: artifact_binding_core::RetirementDecision,
    pub observation_only: bool,
    pub retention_authorized: bool,
    pub deletion_authorized: bool,
    pub non_claims: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeployDiagnostic {
    StaleCompareAndSwap,
    IncompatibleTarget,
    UnreachableSuccessor,
    SemanticHandlerMismatch,
    IncompleteRootInventory {
        root_class: String,
    },
    AmbiguousAttribution,
    LivePinPath {
        root_class: String,
        root_id: String,
        target: String,
    },
}
