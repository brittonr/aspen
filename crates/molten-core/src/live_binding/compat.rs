use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticSurfaceBindings {
    pub manifest: kamacite_core::WireIdentity,
    pub handler_binding: kamacite_core::WireIdentity,
    pub handle: kamacite_core::WireIdentity,
    pub request: kamacite_core::WireIdentity,
    pub response: kamacite_core::WireIdentity,
    pub effect_log: kamacite_core::WireIdentity,
    pub adapter_import: kamacite_core::WireIdentity,
    pub remote_execution: kamacite_core::WireIdentity,
    pub runtime_receipt: kamacite_core::WireIdentity,
    pub replay_identity: kamacite_core::WireIdentity,
    pub evaluation_cache_key: kamacite_core::WireIdentity,
    pub job: kamacite_core::WireIdentity,
    pub upgrade_check: kamacite_core::WireIdentity,
}

impl SemanticSurfaceBindings {
    pub fn identities(&self) -> [&kamacite_core::WireIdentity; SEMANTIC_SURFACE_COUNT] {
        [
            &self.manifest,
            &self.handler_binding,
            &self.handle,
            &self.request,
            &self.response,
            &self.effect_log,
            &self.adapter_import,
            &self.remote_execution,
            &self.runtime_receipt,
            &self.replay_identity,
            &self.evaluation_cache_key,
            &self.job,
            &self.upgrade_check,
        ]
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticCompatibilityAdmissionInput {
    pub compatibility: kamacite_core::SemanticOperationCompatibility,
    pub source_operation: kamacite_core::WireIdentity,
    pub target_operation: kamacite_core::WireIdentity,
    pub context: kamacite_core::CompatibilityContext,
    pub molten_policy_admitted: bool,
    pub capability_admitted: bool,
    pub provenance_admitted: bool,
    pub live_execution: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticCompatibilityAdmission {
    pub source_operation: kamacite_core::WireIdentity,
    pub target_operation: kamacite_core::WireIdentity,
    pub context: kamacite_core::CompatibilityContext,
    pub compatibility_admitted: bool,
    pub runtime_authorized_by_identity: bool,
    pub non_claims: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum SemanticDerivedKind {
    Replay,
    Transcript,
    EvaluationCache,
    Job,
    RemoteExecution,
    UpgradeCheck,
}

impl SemanticDerivedKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Replay => "replay",
            Self::Transcript => "transcript",
            Self::EvaluationCache => "evaluation-cache",
            Self::Job => "job",
            Self::RemoteExecution => "remote-execution",
            Self::UpgradeCheck => "upgrade-check",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticDerivedIdentityInput {
    pub kind: SemanticDerivedKind,
    pub operation: kamacite_core::WireIdentity,
    pub subject_ref: String,
    pub handler_profile_ref: String,
    pub dependency_closure_ref: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LiveBindingError {
    SourcePinMismatch,
    ProductGateDenied { gate: &'static str },
    SharedTransition(String),
    SharedResolution(String),
    MissingDependencyClosure,
    DuplicateDependencyClosure,
    ImplicitNestedLateBinding,
    UnsupportedLateBindingProfile,
    InvalidRootClass(String),
    SharedRetirement(String),
    SemanticOperation(String),
    SemanticSurfaceMismatch,
    SemanticContextDenied,
}

pub fn root_class(value: &str) -> Result<artifact_binding_core::RootClassId, LiveBindingError> {
    artifact_binding_core::RootClassId::try_new(value, IDENTIFIER_MAXIMUM_BYTES)
        .map_err(|error| LiveBindingError::InvalidRootClass(format!("{error:?}")))
}
