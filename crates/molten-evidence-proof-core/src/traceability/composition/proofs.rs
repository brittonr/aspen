//! Aggregate and layered proof manifests, deny-path matrices and proof readbacks.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofObligationInput {
    pub id: String,
    pub class: String,
    pub subject_ref: String,
    pub prerequisite_refs: Vec<String>,
    pub receipt_refs: Vec<String>,
    pub decision: String,
    pub requirement_ids: Vec<String>,
    pub coverage_kind: Option<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregateProofInput {
    pub manifest_id: String,
    pub subject_ref: String,
    pub required_obligation_ids: Vec<String>,
    pub obligations: Vec<ProofObligationInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregateProofManifest<V = molten_preserves_core::model::PackedValue> {
    pub decision: String,
    pub manifest_id: String,
    pub subject_ref: String,
    pub obligations: Vec<ProofObligationInput>,
    pub diagnostics: Vec<String>,
    pub manifest_ref: String,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofLayerInput {
    pub id: String,
    pub role: String,
    pub subject_ref: String,
    pub decision: String,
    pub child_ids: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayeredProofInput {
    pub subject_ref: String,
    pub layers: Vec<ProofLayerInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayeredProofManifest<V = molten_preserves_core::model::PackedValue> {
    pub decision: String,
    pub subject_ref: String,
    pub layers: Vec<ProofLayerInput>,
    pub diagnostics: Vec<String>,
    pub manifest_ref: String,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenyPathCaseInput {
    pub class: String,
    pub fixture_ref: String,
    pub expected_decision: String,
    pub before_state_ref: Option<String>,
    pub after_state_ref: Option<String>,
    pub no_mutation_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenyPathMatrixInput {
    pub gate: String,
    pub subject_ref: String,
    pub cases: Vec<DenyPathCaseInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenyPathMatrix<V = molten_preserves_core::model::PackedValue> {
    pub decision: String,
    pub gate: String,
    pub subject_ref: String,
    pub diagnostics: Vec<String>,
    pub matrix_ref: String,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofReadback {
    pub decision: String,
    pub entries: Vec<ProofReadbackEntry>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofReadbackEntry {
    pub requirement_id: String,
    pub status: String,
    pub positive_receipt_refs: Vec<String>,
    pub negative_receipt_refs: Vec<String>,
    pub artifact_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub caveats: Vec<String>,
}

impl<V> AggregateProofManifest<V> {
    /// The same manifest with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<AggregateProofManifest<W>, E> {
        Ok(AggregateProofManifest {
            decision: self.decision,
            manifest_id: self.manifest_id,
            subject_ref: self.subject_ref,
            obligations: self.obligations,
            diagnostics: self.diagnostics,
            manifest_ref: self.manifest_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> LayeredProofManifest<V> {
    /// The same manifest with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<LayeredProofManifest<W>, E> {
        Ok(LayeredProofManifest {
            decision: self.decision,
            subject_ref: self.subject_ref,
            layers: self.layers,
            diagnostics: self.diagnostics,
            manifest_ref: self.manifest_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> DenyPathMatrix<V> {
    /// The same matrix with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<DenyPathMatrix<W>, E> {
        Ok(DenyPathMatrix {
            decision: self.decision,
            gate: self.gate,
            subject_ref: self.subject_ref,
            diagnostics: self.diagnostics,
            matrix_ref: self.matrix_ref,
            value: map(self.value)?,
        })
    }
}
