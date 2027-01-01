//! Requirements, coverage evidence, verification runs and the traceability manifest.
//!
//! Types that carry a canonical value are generic over the value type `V`: packed values in the
//! kernel, the shell's `IOValue` after `try_map_value`.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecSource {
    pub source: String,
    pub markdown: String,
    pub changed: bool,
    pub default_kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementInput {
    pub id: String,
    pub source: String,
    pub kind: String,
    pub changed: bool,
}

/// Whether a coverage artifact's referenced verification target exists on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TargetPresence {
    Present,
    Missing,
}

impl TargetPresence {
    pub const fn is_present(self) -> bool {
        matches!(self, Self::Present)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationArtifact {
    pub target: String,
    pub command: String,
    pub artifact_ref: String,
    pub artifact_refs: Vec<String>,
    pub target_exists: bool,
    pub artifact_present: bool,
    pub source: String,
    pub receipt_ref: Option<String>,
    pub expected_decision: String,
    /// Diagnostics of the verification run receipt this evidence came from. A valid run has none;
    /// any diagnostic marks an invalid run that cannot qualify as coverage.
    pub receipt_diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageInput {
    pub requirement_id: String,
    pub positive: Vec<VerificationArtifact>,
    pub negative: Vec<VerificationArtifact>,
    pub exemption: Option<CoverageExemption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageExemption {
    pub class: String,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceabilityInput {
    pub requirements: Vec<RequirementInput>,
    pub coverage: Vec<CoverageInput>,
    pub require_receipt_backed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceabilityEntry {
    pub requirement_id: String,
    pub source: String,
    pub kind: String,
    pub changed: bool,
    pub status: String,
    pub diagnostics: Vec<String>,
    pub positive: Vec<VerificationArtifact>,
    pub negative: Vec<VerificationArtifact>,
    pub exemption: Option<CoverageExemption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceabilityManifest<V = molten_preserves_core::model::PackedValue> {
    pub decision: String,
    pub entries: Vec<TraceabilityEntry>,
    pub summary: TraceabilitySummary,
    pub manifest_ref: String,
    pub value: V,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceabilitySummary {
    pub covered: Vec<String>,
    pub exempt: Vec<String>,
    pub missing_positive: Vec<String>,
    pub missing_negative: Vec<String>,
    pub stale_reference: Vec<String>,
    pub unsupported: Vec<String>,
    pub compatibility_only: Vec<String>,
}

pub use self::outcomes::*;

mod outcomes {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct VerificationRunInput {
        pub requirement_id: String,
        pub coverage_kind: String,
        pub target: String,
        pub argv: Vec<String>,
        pub profile_ref: String,
        pub toolchain_refs: Vec<String>,
        pub exit_status: i64,
        pub stdout_ref: String,
        pub stderr_ref: String,
        pub artifact_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct VerificationRunReceipt<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub requirement_id: String,
        pub coverage_kind: String,
        pub target: String,
        pub argv: Vec<String>,
        pub profile_ref: String,
        pub toolchain_refs: Vec<String>,
        pub exit_status: i64,
        pub stdout_ref: String,
        pub stderr_ref: String,
        pub artifact_refs: Vec<String>,
        pub diagnostics: Vec<String>,
        pub receipt_ref: String,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReceiptCoverageSource<V = molten_preserves_core::model::PackedValue> {
        pub value: V,
        pub target_exists: bool,
    }
}

impl<V> TraceabilityManifest<V> {
    /// The same manifest with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<TraceabilityManifest<W>, E> {
        Ok(TraceabilityManifest {
            decision: self.decision,
            entries: self.entries,
            summary: self.summary,
            manifest_ref: self.manifest_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> VerificationRunReceipt<V> {
    /// The same receipt with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<VerificationRunReceipt<W>, E> {
        Ok(VerificationRunReceipt {
            decision: self.decision,
            requirement_id: self.requirement_id,
            coverage_kind: self.coverage_kind,
            target: self.target,
            argv: self.argv,
            profile_ref: self.profile_ref,
            toolchain_refs: self.toolchain_refs,
            exit_status: self.exit_status,
            stdout_ref: self.stdout_ref,
            stderr_ref: self.stderr_ref,
            artifact_refs: self.artifact_refs,
            diagnostics: self.diagnostics,
            receipt_ref: self.receipt_ref,
            value: map(self.value)?,
        })
    }
}

/// Coverage of `requirement_id` with no evidence and no exemption.
pub(super) fn empty_coverage(requirement_id: &str) -> CoverageInput {
    CoverageInput {
        requirement_id: requirement_id.to_owned(),
        positive: Vec::new(),
        negative: Vec::new(),
        exemption: None,
    }
}
