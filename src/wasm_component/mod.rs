pub(crate) mod admission;
pub mod consumer;
mod effect;
mod evidence;
pub mod fabric;
mod imports;
mod migration;
mod model;
mod profile;
pub(crate) mod runtime;
mod slicing;
pub mod witrpc;

mod core_facade {
    mod admission_exports {
        pub use super::super::admission::ArtifactFacts;
        pub use super::super::admission::COMPONENT_INVOKE_EXPORT;
        pub use super::super::admission::ExecutionPlan;
        pub use super::super::admission::GrowthFacts;
        pub use super::super::admission::ImportGrant;
        pub use super::super::admission::plan_execution;
        pub use super::super::migration::classify_artifact;
        pub use super::super::migration::classify_for_profile;
    }

    mod effect_consts {
        pub use super::super::effect::HOST_BLOB_CAPABILITY;
        pub use super::super::effect::HOST_MAX_DEPTH;
        pub use super::super::effect::HOST_MAX_NODES;
        pub use super::super::effect::HOST_PAYLOAD_BYTES;
        pub use super::super::effect::HOST_PROFILE_ID;
        pub use super::super::effect::HOST_REQUEST_IMPORT;
        pub use super::super::effect::HOST_REQUEST_SCHEMA;
        pub use super::super::effect::HOST_RESPONSE_SCHEMA;
        pub use super::super::effect::HOST_WIT_PACKAGE;
        pub use super::super::effect::HOST_WIT_SOURCE_REF;
        pub use super::super::effect::HOST_WIT_WORLD;
    }

    mod effect_ops {
        pub use super::super::effect::HostRequest;
        pub use super::super::effect::HostRequestInput;
        pub use super::super::effect::HostResponse;
        pub use super::super::effect::HostResponseInput;
        pub use super::super::effect::decode_host_request;
        pub use super::super::effect::decode_host_response;
        pub use super::super::effect::encode_host_request;
        pub use super::super::effect::encode_host_response;
        pub use super::super::effect::host;
        pub use super::super::effect::host_world;
    }

    mod model_core {
        pub use super::super::model::ArtifactKind;
        pub use super::super::model::Consumer;
        pub use super::super::model::Denial;
        pub use super::super::model::DenialClass;
        pub use super::super::model::DeterminismProfile;
        pub use super::super::model::EvidenceScope;
        pub use super::super::model::FeatureCohort;
        pub use super::super::model::GrowthStrategy;
    }

    mod model_runtime {
        pub use super::super::model::ProfileExport;
        pub use super::super::model::RequestedExecutionProfile;
        pub use super::super::model::ResourceLimits;
        pub use super::super::model::Result;
        pub use super::super::model::RuntimeProfile;
        pub use super::super::model::SlicingProfile;
        pub use super::super::model::ToolchainCohort;
        pub use super::super::model::WitCohort;
    }

    mod profile_exports {
        pub use super::super::profile::COMPONENT_NON_CLAIMS;
        pub use super::super::profile::COMPONENT_PROFILE_ID;
        pub use super::super::profile::COMPONENT_WIT_PACKAGE;
        pub use super::super::profile::COMPONENT_WIT_SOURCE_REF;
        pub use super::super::profile::COMPONENT_WIT_WORLD;
        pub use super::super::profile::TIME_SLICED_PROFILE_ID;
        pub use super::super::profile::hosted;
        pub use super::super::profile::r#ref;
        pub use super::super::profile::supported;
        pub use super::super::profile::time_sliced;
        pub use super::super::profile::validate_runtime;
    }

    mod runtime_exports {
        pub use super::super::runtime::EffectRequestHost;
        pub use super::super::runtime::Engine;
        pub use super::super::runtime::ExecutionOutcome;
        pub use super::super::runtime::ExecutionRequest;
        pub use super::super::runtime::SliceProgress;
        pub use super::super::runtime::SlicedExecution;
        pub use super::super::runtime::source_cohort;
    }

    mod slicing_exports {
        pub use super::super::slicing::ContinuationKey;
        pub use super::super::slicing::PendingTurn;
        pub use super::super::slicing::SliceBoundary;
        pub use super::super::slicing::SliceBudget;
        pub use super::super::slicing::SliceIssue;
        pub use super::super::slicing::SliceLedger;
        pub use super::super::slicing::SliceReplayMismatch;
        pub use super::super::slicing::admit_requested_profile;
    }

    pub use self::admission_exports::*;
    pub use self::effect_consts::*;
    pub use self::effect_ops::*;
    pub use self::model_core::*;
    pub use self::model_runtime::*;
    pub use self::profile_exports::*;
    pub use self::runtime_exports::*;
    pub use self::slicing_exports::*;
}

mod evidence_facade {
    mod materialization_exports {
        pub use super::super::evidence::Admission;
        pub use super::super::evidence::AdmissionEnvelope;
        pub use super::super::evidence::ArtifactSource;
        pub use super::super::evidence::COMPONENT_ADMISSION_ENVELOPE_SCHEMA;
        pub use super::super::evidence::MANTLE_COMPONENT_BUNDLE_SCHEMA;
        pub use super::super::evidence::MantleBundle;
        pub use super::super::evidence::MaterializedObjectIdentity;
        pub use super::super::evidence::VerifiedBundle;
        pub use super::super::evidence::mantle_bundle_ref;
        pub use super::super::evidence::verify;
    }

    mod receipt_exports {
        pub use super::super::evidence::COMPONENT_RECEIPT_SCHEMA;
        pub use super::super::evidence::Decision;
        pub use super::super::evidence::ExecutionRecord;
        pub use super::super::evidence::Input;
        pub use super::super::evidence::Stage;
        pub use super::super::evidence::build;
        pub use super::super::evidence::replay_receipts_match;
        pub use super::super::evidence::summary;
        pub use super::super::evidence::validate;
        pub use super::super::evidence::validate_against;
        pub use super::super::evidence::validate_chain;
        pub use super::super::evidence::value;
    }

    mod imports_types {
        pub use super::super::imports::ADMISSION_EVIDENCE_SCHEMA;
        pub use super::super::imports::ADMISSION_NON_CLAIMS;
        pub use super::super::imports::ADMISSION_VERIFIER;
        pub use super::super::imports::AdmissionEvidence;
        pub use super::super::imports::AdmissionInput;
        pub use super::super::imports::AdmissionRecord;
        pub use super::super::imports::DeclaredManifest;
        pub use super::super::imports::DeclaredObservation;
        pub use super::super::imports::DeclaredVerdict;
        pub use super::super::imports::DeclaredWorld;
        pub use super::super::imports::MANIFEST_SCHEMA;
        pub use super::super::imports::ManifestInput;
    }

    mod imports_ops {
        pub use super::super::imports::ManifestSource;
        pub use super::super::imports::admission_evidence_value;
        pub use super::super::imports::admit_declared;
        pub use super::super::imports::build_admission_evidence;
        pub use super::super::imports::build_manifest;
        pub use super::super::imports::declared_world;
        pub use super::super::imports::expected_extraction_tool;
        pub use super::super::imports::facts_observation;
        pub use super::super::imports::manifest_value;
        pub use super::super::imports::observe_artifact_surface;
        pub use super::super::imports::record_surface_admission;
        pub use super::super::imports::validate_admission_evidence;
    }

    mod imports_extra {
        pub use super::super::imports::ArtifactSurfaceTarget;
        pub use super::super::imports::validate_non_claims;
    }

    pub use self::imports_extra::*;
    pub use self::imports_ops::*;
    pub use self::imports_types::*;
    pub use self::materialization_exports::*;
    pub use self::receipt_exports::*;
}

pub use self::core_facade::*;
pub use self::evidence_facade::*;

#[cfg(test)]
pub(crate) fn test_identity_bytes() -> Vec<u8> {
    tests::support::identity_bytes()
}

#[cfg(test)]
pub(crate) fn test_alternate_bytes() -> Vec<u8> {
    tests::support::invalid_output_bytes()
}

#[cfg(test)]
pub(crate) fn test_precompiled_bytes() -> Vec<u8> {
    // A native-code artifact is never portable component input; any engine yields one.
    wasmtime::Engine::default()
        .precompile_component(&test_identity_bytes())
        .expect("precompiled component test fixture")
}

#[cfg(test)]
mod tests;
