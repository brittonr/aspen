//! The strict Octet source-gate binding of a plan. Validating a gate receipt reads the shell's
//! workspace, so the shell supplies it through [`SourceGatePort`]; the kernel owns the subject, the
//! bounds, and the admission decision.

use molten_preserves_core::build::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// One gate receipt's validation: its canonical validation ref and whether it passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceGateVerdict {
    pub validation_ref: String,
    pub is_pass: bool,
}

/// Validates strict Octet source-gate receipts of representation `G` for the `upgrade-plan`
/// consumer and the given subject.
pub trait SourceGatePort<G> {
    type Error: From<KernelError>;

    fn validate_source_gate(&mut self, subject_ref: &str, receipt: &G) -> Result<SourceGateVerdict, Self::Error>;
}

/// The subject every source gate of a plan binds: its session and sorted affected refs.
pub fn source_gate_subject_ref(session_id: &str, affected_refs: &[String]) -> String {
    canonical_hash(&record("upgrade-source-gate-subject-v1", vec![
        string(session_id),
        refs_sequence(&codec::sorted_refs(affected_refs.to_vec())),
    ]))
}

/// The validation refs of every gate receipt; denied unless at least one receipt is given and
/// every validation passes.
pub(crate) fn validate_upgrade_source_gates<G, P>(
    input: &UpgradePlanInput<G>,
    gates: &mut P,
) -> Result<Vec<String>, P::Error>
where
    P: SourceGatePort<G>,
{
    if input.source_gate_receipt_values.is_empty() {
        return Err(
            KernelError::invalid_harness("upgrade plan requires strict Octet source gate receipt values").into()
        );
    }
    codec::ensure_count_at_most(
        input.source_gate_receipt_values.len(),
        MAX_UPGRADE_SOURCE_GATES,
        "upgrade source gate receipt values",
    )?;
    let subject_ref = source_gate_subject_ref(&input.session_id, &input.affected_refs);
    let mut validation_refs = Vec::new();
    let mut diagnostics = Vec::new();
    for receipt in &input.source_gate_receipt_values {
        let verdict = gates.validate_source_gate(&subject_ref, receipt)?;
        let label = "upgrade source gate validation refs";
        codec::push(&mut validation_refs, verdict.validation_ref.clone(), MAX_UPGRADE_SOURCE_GATES, label)?;
        if !verdict.is_pass {
            let diagnostic = format!("strict Octet source gate validation {} denied", verdict.validation_ref);
            codec::push(&mut diagnostics, diagnostic, MAX_UPGRADE_DIAGNOSTICS, "upgrade source gate diagnostics")?;
        }
    }
    if validation_refs.is_empty() || !diagnostics.is_empty() {
        let message = format!("upgrade plan source gate validation failed: {}", diagnostics.join("; "));
        return Err(KernelError::invalid_harness(message).into());
    }
    debug_assert!(!validation_refs.is_empty());
    debug_assert!(diagnostics.is_empty());
    Ok(validation_refs)
}
