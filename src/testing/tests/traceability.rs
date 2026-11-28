//! Requirement-traceability shell tests: the manifest, receipt and proof fixtures and the
//! byte-parity guards.

type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
type MoltenError = crate::error::Failure;

fn verification_run_receipt_value(
    input: &VerificationRunInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<IoValue> {
    let value = molten_evidence_proof_core::traceability::verification_run_receipt_value(input, decision, diagnostics);
    unpack(kernel(value)?)
}

fn required_deny_classes() -> &'static [&'static str] {
    molten_evidence_proof_core::traceability::REQUIRED_DENY_CLASSES
}

fn layer_cycles(by_id: &OrderedMap<String, &ProofLayerInput>) -> Result<Vec<String>> {
    kernel(molten_evidence_proof_core::traceability::layer_cycles(by_id))
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

include!("../traceability/parts/tests/p000/body.rs");
include!("../traceability/parts/tests/p001/body.rs");
include!("../traceability/parts/tests/p002/body.rs");
include!("../traceability/parts/tests/p003/body.rs");

#[path = "traceability/manifests.rs"]
mod manifests;
#[path = "traceability/proofs.rs"]
mod proofs;
