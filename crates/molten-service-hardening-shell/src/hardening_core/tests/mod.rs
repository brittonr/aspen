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

struct MatrixEntrySpec<'a> {
    id: &'a str,
    kind: &'a str,
}

struct ReplayRunSpec<'a> {
    role: &'a str,
    label: &'a str,
}

struct SemanticProfileSpec<'a> {
    id: &'a str,
    scope: &'a str,
    cost: &'a str,
}

use super::*;

mod bounds;
mod checks;
mod controls;
mod gates;
mod receipts;

use self::bounds::*;

#[test]
fn evidence_matrix_manifest_accepts_positive_and_negative_entries() {
    bounds::check_evidence_matrix_accepts_positive_and_negative();
}

#[test]
fn evidence_matrix_manifest_denies_missing_negative_and_stale_id() {
    bounds::check_evidence_matrix_denies_missing_negative_and_stale();
}
