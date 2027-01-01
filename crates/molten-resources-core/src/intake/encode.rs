//! The canonical admission receipt of an admission chain result.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn admission_chain_result_to_value(result: &AdmissionChainResult) -> PackedValue {
    let phase_values = result.phase_results.iter().map(phase_value).collect();
    record("resource-admission-receipt-v1", vec![
        symbol(result.operation.as_str()),
        bool_value(BooleanAtom::from(result.pass)),
        record("phases", vec![sequence(phase_values)]),
        optional_ref_value(result.commit_plan_ref.as_deref()),
        diagnostics_value(&result.diagnostics),
    ])
}

fn phase_value(phase: &PhaseResult) -> PackedValue {
    record("admission-phase", vec![
        symbol(phase.phase.as_str()),
        symbol(phase.decision.as_str()),
        refs_sequence(&phase.evidence_refs),
        diagnostics_value(&phase.diagnostics),
    ])
}

fn diagnostics_value(diagnostics: &[String]) -> PackedValue {
    record("diagnostics", vec![refs_sequence(diagnostics)])
}
