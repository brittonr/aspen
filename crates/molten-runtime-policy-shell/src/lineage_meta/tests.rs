//! Shell provenance tests over `IOValue` artifacts, ledger artifact kinds and Hegel properties.

use super::*;

struct RefKind<'a>(&'a str);

fn synthetic_ref(kind: RefKind<'_>, label: &str) -> Result<String> {
    Ok(molten_evidence_proof_core::origin::synthetic_ref(
        molten_evidence_proof_core::origin::SyntheticRefSpec { kind: kind.0, label },
    ))
}

fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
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

/// The kernel's provenance record is byte-identical to the record the shell built with the rail's
/// `IOValue` builders before the extraction.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
#[test]
fn provenance_record_bytes_match_the_rail_encoding() {
    let artifact_ref = synthetic_ref(RefKind("artifact"), "parity").expect("artifact ref");
    let refs = vec![synthetic_ref(RefKind("source"), "parity").expect("source ref")];
    let kernel = record_value(&RecordInput {
        artifact_ref: &artifact_ref,
        trust_state: TRUST_STATE_REVIEWED,
        source_refs: &refs,
        dependency_closure_ref: &refs[0],
        toolchain_refs: &refs,
        builder_ref: &refs[0],
        review_refs: &refs,
        test_refs: &[],
        source_gate_refs: &[],
        policy_refs: &refs,
        build_record_refs: &[],
    })
    .expect("record value");
    let seq = |values: &[String]| sequence(values.iter().map(string).collect());
    let expected = record("provenance-record-v1", vec![
        string(molten_preserves_shell::PROVENANCE_RECORD_SCHEMA),
        record("artifact", vec![string(&artifact_ref)]),
        record("trust-state", vec![string(TRUST_STATE_REVIEWED)]),
        record("source", vec![seq(&refs)]),
        record("dependency-closure", vec![string(&refs[0])]),
        record("toolchain", vec![seq(&refs)]),
        record("builder", vec![string(&refs[0])]),
        record("review", vec![seq(&refs)]),
        record("tests", vec![seq(&[])]),
        record("source-gates", vec![seq(&[])]),
        record("policy", vec![seq(&refs)]),
        record("build-records", vec![seq(&[])]),
    ]);
    assert_eq!(canonical_hash(&kernel).expect("kernel ref"), canonical_hash(&expected).expect("rail ref"));
    let synthetic =
        molten_preserves_shell::record("provenance-synthetic-ref-v1", vec![string("source"), string("parity")]);
    assert_eq!(refs[0], canonical_hash(&synthetic).expect("synthetic ref"));
}

mod binding;
mod evaluation;
mod parity;
mod profiles;
