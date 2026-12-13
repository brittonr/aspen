//! Requirement-traceability shell tests: the manifest, receipt and proof fixtures and the
//! byte-parity guards.

type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
type MoltenError = molten_node_host::error::Failure;

fn verification_run_receipt_value(
    input: &VerificationRunInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<IoValue> {
    let value = molten_evidence_proof_core::conformance::verification_run_receipt_value(input, decision, diagnostics);
    unpack(kernel(value)?)
}

fn required_deny_classes() -> &'static [&'static str] {
    molten_evidence_proof_core::conformance::REQUIRED_DENY_CLASSES
}

fn layer_cycles(by_id: &OrderedMap<String, &ProofLayerInput>) -> Result<Vec<String>> {
    kernel(molten_evidence_proof_core::conformance::layer_cycles(by_id))
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

use super::*;

mod audit;
mod laws;
mod ledger;
mod manifests;
mod proofs;
mod support;

use self::support::*;
