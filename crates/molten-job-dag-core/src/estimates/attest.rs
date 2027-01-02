//! Analysis receipts for plans, profiles, fusion previews, and sync plans.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// One analysis receipt: which artifact an operation produced for a graph and request.
#[derive(Debug, Clone, Copy)]
pub struct AnalysisReceiptValueInput<'a> {
    pub label: &'static str,
    pub schema: &'static str,
    pub operation: &'static str,
    pub job_ref: &'a str,
    pub request_ref: &'a str,
    pub artifact_ref: &'a str,
    pub diagnostics: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

pub fn analysis_receipt_value(input: AnalysisReceiptValueInput<'_>) -> Result<PackedValue> {
    validate_ref(input.job_ref, molten_preserves_core::view::FieldLabel("job analysis receipt job ref"))?;
    validate_ref(input.request_ref, molten_preserves_core::view::FieldLabel("job analysis receipt request ref"))?;
    validate_ref(input.artifact_ref, molten_preserves_core::view::FieldLabel("job analysis receipt artifact ref"))?;
    let mut checks = input.checks.to_vec();
    checks.push(("canonical-receipt", "pass"));
    Ok(record(input.label, vec![
        string(input.schema),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string("pass")]),
        record("job", vec![string(input.job_ref)]),
        record("request", vec![string(input.request_ref)]),
        record("artifact", vec![string(input.artifact_ref)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        checks_value(&checks),
    ]))
}
