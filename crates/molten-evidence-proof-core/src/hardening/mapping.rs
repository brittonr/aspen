//! Value conversion of the hardening receipts, so the shell can carry them as `IOValue`.

use super::model::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

impl<V> BoundaryCoverageGate<V> {
    /// The same gate with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<BoundaryCoverageGate<W>, E> {
        Ok(BoundaryCoverageGate {
            decision: self.decision,
            observed_classes: self.observed_classes,
            missing_classes: self.missing_classes,
            diagnostics: self.diagnostics,
            gate_ref: self.gate_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> EvidenceMatrixManifest<V> {
    /// The same manifest with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<EvidenceMatrixManifest<W>, E> {
        Ok(EvidenceMatrixManifest {
            decision: self.decision,
            diagnostics: self.diagnostics,
            missing_positive: self.missing_positive,
            missing_negative: self.missing_negative,
            manifest_ref: self.manifest_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> TamperMatrix<V> {
    /// The same matrix with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<TamperMatrix<W>, E> {
        Ok(TamperMatrix {
            decision: self.decision,
            diagnostics: self.diagnostics,
            generated_cases: self.generated_cases,
            matrix_ref: self.matrix_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> CiTestRunReceipt<V> {
    /// The same receipt with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<CiTestRunReceipt<W>, E> {
        Ok(CiTestRunReceipt {
            decision: self.decision,
            diagnostics: self.diagnostics,
            receipt_ref: self.receipt_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> HegelCounterexampleFixture<V> {
    /// The same fixture with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<HegelCounterexampleFixture<W>, E> {
        Ok(HegelCounterexampleFixture {
            decision: self.decision,
            diagnostics: self.diagnostics,
            fixture_ref: self.fixture_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> ReplaySmokeGate<V> {
    /// The same gate with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<ReplaySmokeGate<W>, E> {
        Ok(ReplaySmokeGate {
            decision: self.decision,
            diagnostics: self.diagnostics,
            gate_ref: self.gate_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> NextestProfileMatrix<V> {
    /// The same matrix with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<NextestProfileMatrix<W>, E> {
        Ok(NextestProfileMatrix {
            decision: self.decision,
            diagnostics: self.diagnostics,
            matrix_ref: self.matrix_ref,
            value: map(self.value)?,
        })
    }
}

impl<V> CliReceiptFirstGate<V> {
    /// The same gate with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<CliReceiptFirstGate<W>, E> {
        Ok(CliReceiptFirstGate {
            decision: self.decision,
            diagnostics: self.diagnostics,
            gate_ref: self.gate_ref,
            value: map(self.value)?,
        })
    }
}
