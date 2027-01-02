//! Re-export of the pure component runtime model owned by `molten-wasm-policy-core`.

mod types_facade {
    pub use molten_wasm_policy_core::component::model::ArtifactKind;
    pub use molten_wasm_policy_core::component::model::Consumer;
    pub use molten_wasm_policy_core::component::model::Denial;
    pub use molten_wasm_policy_core::component::model::DenialClass;
    pub use molten_wasm_policy_core::component::model::DeterminismProfile;
    pub use molten_wasm_policy_core::component::model::EvidenceScope;
    pub use molten_wasm_policy_core::component::model::FeatureCohort;
    pub use molten_wasm_policy_core::component::model::GrowthStrategy;
    pub use molten_wasm_policy_core::component::model::ProfileExport;
    pub use molten_wasm_policy_core::component::model::RequestedExecutionProfile;
}

mod runtime_facade {
    pub use molten_wasm_policy_core::component::model::ResourceLimits;
    pub use molten_wasm_policy_core::component::model::Result;
    pub use molten_wasm_policy_core::component::model::RuntimeProfile;
    pub use molten_wasm_policy_core::component::model::SlicingProfile;
    pub use molten_wasm_policy_core::component::model::ToolchainCohort;
    pub use molten_wasm_policy_core::component::model::WitCohort;
    pub use molten_wasm_policy_core::component::model::content_ref;
    pub use molten_wasm_policy_core::component::model::sorted_unique;
    pub use molten_wasm_policy_core::component::model::valid_content_ref;
    pub use molten_wasm_policy_core::component::model::valid_ref_collection;
}

pub use self::runtime_facade::*;
pub use self::types_facade::*;
