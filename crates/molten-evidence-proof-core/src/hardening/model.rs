//! Testing-hardening inputs and gate receipts.
//!
//! Each receipt carries its canonical value `V`: packed values in the kernel, the shell's
//! `IOValue` after `try_map_value`.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryObservationInput {
    pub class: String,
    pub polarity: String,
    pub requirement_id: String,
    pub evidence_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryRequirementInput {
    pub class: String,
    pub polarity: String,
    pub requirement_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryCoverageExemptionInput {
    pub class: String,
    pub reason: String,
    pub evidence_ref: String,
    pub scope: String,
    pub caveat: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryCoverageGateInput {
    pub report_ref: String,
    pub suite_ref: String,
    pub required: Vec<BoundaryRequirementInput>,
    pub observed: Vec<BoundaryObservationInput>,
    pub exemptions: Vec<BoundaryCoverageExemptionInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixEntryInput {
    pub requirement_id: String,
    pub coverage_kind: String,
    pub evidence_scope: String,
    pub target: String,
    pub command: String,
    pub artifact_refs: Vec<String>,
    pub receipt_ref: Option<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixExemptionInput {
    pub requirement_id: String,
    pub reason: String,
    pub evidence_ref: String,
    pub scope: String,
    pub review_note: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixInput {
    pub requirements: Vec<crate::conformance::RequirementInput>,
    pub entries: Vec<MatrixEntryInput>,
    pub exemptions: Vec<MatrixExemptionInput>,
}

pub use self::outputs::*;
pub use self::params::*;

mod params {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CiTestCounts {
        pub total: u64,
        pub passed: u64,
        pub failed: u64,
        pub skipped: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CiTestRunInput {
        pub source_ref: String,
        pub profile_id: String,
        pub command_surface: String,
        pub nextest_config_ref: String,
        pub cargo_metadata_ref: String,
        pub binaries_metadata_ref: String,
        pub junit_ref: String,
        pub counts: CiTestCounts,
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub caveats: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TamperFamilyInput {
        pub family: String,
        pub control_ref: String,
        pub parser: String,
        pub gate: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TamperCaseInput {
        pub family: String,
        pub mutation: String,
        pub fixture_ref: String,
        pub expected_diagnostic: String,
        pub decision: String,
        pub pass_evidence_ref: Option<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TamperMatrixInput {
        pub subject_ref: String,
        pub families: Vec<TamperFamilyInput>,
        pub cases: Vec<TamperCaseInput>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct HegelCounterexampleInput {
        pub property_id: String,
        pub requirement_ids: Vec<String>,
        pub generator_profile_ref: String,
        pub generation_seed: String,
        pub shrink_path: Vec<String>,
        pub shrunk_input_ref: String,
        pub replay_identity_ref: String,
        pub trace_refs: Vec<String>,
        pub receipt_refs: Vec<String>,
        pub diagnostics: Vec<String>,
        pub confidentiality: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct HegelPromotionInput {
        pub source_fixture_ref: String,
        pub new_suite_entry_ref: String,
        pub review_ref: String,
        pub property_id: String,
        pub reason: String,
        pub status: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReplaySmokeRunInput {
        pub role: String,
        pub report_ref: String,
        pub final_state_ref: String,
        pub effect_log_ref: String,
        pub trace_ref: String,
        pub diagnostics: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReplaySmokeInput {
        pub suite_id: String,
        pub eligibility: String,
        pub runs: Vec<ReplaySmokeRunInput>,
        pub variance: Vec<String>,
        pub diagnostic_caveats: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SemanticProfileInput {
        pub profile_id: String,
        pub evidence_scope: String,
        pub command_surface: String,
        pub filter_expression: String,
        pub retry_policy: String,
        pub expected_artifacts: Vec<String>,
        pub expected_junit_path: String,
        pub cost_class: String,
        pub caveats: Vec<String>,
        pub excluded_partitions: Vec<String>,
        pub platform_required: bool,
        pub platform_available: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NextestProfileMatrixInput {
        pub profiles: Vec<SemanticProfileInput>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CliReceiptFirstInput {
        pub command: String,
        pub evidence_bearing: bool,
        pub canonical_artifact_refs: Vec<String>,
        pub rendered_output_kinds: Vec<String>,
        pub negative_case: bool,
        pub failure_artifact_ref: Option<String>,
        pub diagnostics: Vec<String>,
    }
}

mod outputs {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BoundaryCoverageGate<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub observed_classes: Vec<String>,
        pub missing_classes: Vec<String>,
        pub diagnostics: Vec<String>,
        pub gate_ref: String,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MatrixManifest<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub missing_positive: Vec<String>,
        pub missing_negative: Vec<String>,
        pub manifest_ref: String,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TamperMatrix<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub generated_cases: Vec<TamperCaseInput>,
        pub matrix_ref: String,
        pub value: V,
    }

    /// A receipt that is only a decision, its diagnostics, its ref and its canonical value:
    /// CI test runs and Hegel promotions.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CiTestRunReceipt<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub receipt_ref: String,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct HegelCounterexampleFixture<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub fixture_ref: String,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReplaySmokeGate<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub gate_ref: String,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NextestProfileMatrix<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub matrix_ref: String,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CliReceiptFirstGate<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub gate_ref: String,
        pub value: V,
    }
}
