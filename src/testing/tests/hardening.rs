//! Testing-hardening shell tests: the gate fixtures and the byte-parity guards.

const DECISION_DENY: &str = molten_evidence_proof_core::hardening::DECISION_DENY;
const DECISION_PASS: &str = molten_evidence_proof_core::hardening::DECISION_PASS;
const EVIDENCE_ONLY_CAVEAT: &str = molten_evidence_proof_core::hardening::EVIDENCE_ONLY_CAVEAT;
const JUNIT_ARTIFACT: &str = molten_evidence_proof_core::hardening::JUNIT_ARTIFACT;
const NEXTEST_ALL_FILTER: &str = molten_evidence_proof_core::hardening::NEXTEST_ALL_FILTER;

type ProfileRowInput<'a> = molten_evidence_proof_core::hardening::ProfileRowInput<'a>;

fn semantic_profile_row(input: ProfileRowInput<'_>) -> SemanticProfileInput {
    molten_evidence_proof_core::hardening::semantic_profile_row(input)
}

fn required_semantic_profiles() -> &'static [&'static str] {
    molten_evidence_proof_core::hardening::REQUIRED_SEMANTIC_PROFILES
}

fn required_tamper_mutations() -> &'static [&'static str] {
    molten_evidence_proof_core::hardening::REQUIRED_TAMPER_MUTATIONS
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/parts/hardening/tests/m000/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/parts/hardening/tests/m000/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/parts/hardening/tests/m000/p002/body.rs"));

#[path = "hardening/gates.rs"]
mod gates;
#[path = "hardening/receipts.rs"]
mod receipts;
