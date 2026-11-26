//! State-machine proof traces bound to lifecycle transition receipts.
//!
//! The trace validator lives in `molten-evidence-proof-core`; this shell supplies the receipt
//! evidence the root crate carries (`preserves::IOValue` lifecycle records) and verifies it with
//! the lifecycle transition-receipt validator.

pub use molten_evidence_proof_core::prooftrace::Validation;

type IoValue = preserves::IOValue;
type ReceiptBinding = molten_evidence_proof_core::prooftrace::ReceiptBinding;

/// The receipt evidence one proof-trace step carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiptEvidence {
    LifecycleTransition {
        transition_value: IoValue,
        receipt_value: IoValue,
    },
}

pub type Step = molten_evidence_proof_core::prooftrace::Step<ReceiptEvidence>;
pub type Run<'a> = molten_evidence_proof_core::prooftrace::Run<'a, ReceiptEvidence>;

/// Verifies lifecycle transition receipts for the kernel's trace validator.
#[derive(Debug, Clone, Copy, Default)]
struct LifecycleReceipts;

impl molten_evidence_proof_core::prooftrace::StepReceiptVerifier<ReceiptEvidence> for LifecycleReceipts {
    type Error = crate::error::Failure;

    fn verify(&self, receipt: &ReceiptEvidence, receipt_ref: &str) -> crate::error::Result<ReceiptBinding> {
        match receipt {
            ReceiptEvidence::LifecycleTransition {
                transition_value,
                receipt_value,
            } => {
                let validation =
                    crate::lifecycle::validate_transition_receipt(transition_value, receipt_value, Some(receipt_ref))?;
                Ok(ReceiptBinding {
                    transition_ref: validation.transition_ref,
                    decision: validation.decision,
                    diagnostics: validation.diagnostics,
                })
            }
        }
    }
}

/// Validates a proof trace whose steps carry lifecycle transition receipts.
pub fn validate(trace: &Run<'_>) -> Validation {
    molten_evidence_proof_core::prooftrace::validate(trace, &LifecycleReceipts)
}

#[cfg(test)]
mod tests {
    include!("prooftrace/parts/tests/p000/body.rs");
    include!("prooftrace/parts/tests/p001/body.rs");
}
