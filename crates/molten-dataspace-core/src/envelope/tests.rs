use super::ActorId;
use super::Capability;
use super::ContentRef;
use super::ENVELOPE_VERSION;
use super::Envelope;
use super::EnvelopeInput;
use super::EvidenceRef;
use super::MAX_ACTOR_ID_BYTES;
use super::MAX_CAPABILITY_BYTES;
use crate::value::RuntimeValue;

fn ref_from_bytes(bytes: &[u8]) -> String {
    molten_preserves_core::build::content_ref_from_bytes(bytes)
}

fn fixture_envelope() -> Envelope {
    Envelope::new(EnvelopeInput {
        sender: ActorId::parse("actor:alice").expect("actor id"),
        subject: RuntimeValue::string("molten.runtime.local.subject"),
        body: RuntimeValue::string("hello"),
        blob_refs: vec![ContentRef::parse(&ref_from_bytes(b"blob-a")).expect("blob ref")],
        capabilities: vec![Capability::parse("send:molten.runtime.local.subject").expect("capability")],
        evidence_refs: vec![EvidenceRef::parse(ref_from_bytes(b"evidence-a")).expect("evidence ref")],
    })
    .expect("envelope")
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn envelope_hash_is_the_identity_of_its_canonical_bytes() {
    let envelope = fixture_envelope();
    let bytes = envelope.canonical_bytes();
    assert_eq!(envelope.canonical_hash(), ref_from_bytes(&bytes));
    let mut other = envelope.clone();
    other.body = RuntimeValue::string("goodbye");
    assert_ne!(other.canonical_hash(), envelope.canonical_hash());
}

#[test]
fn envelope_boundary_uses_preserves_refs_for_comms() {
    let envelope = fixture_envelope();
    let boundary = envelope.boundary();
    assert_eq!(boundary.envelope_ref, envelope.canonical_hash());
    assert_eq!(boundary.subject_ref, envelope.subject.value_ref());
    assert_eq!(boundary.body_ref, envelope.body.value_ref());
    assert_eq!(boundary.blob_refs.as_slice(), envelope.blob_refs.as_slice());
    assert_eq!(boundary.evidence_refs.as_slice(), envelope.evidence_refs.as_slice());
    for reference in [boundary.envelope_ref, boundary.subject_ref, boundary.body_ref] {
        assert!(reference.starts_with("blake3:"));
    }
}

#[test]
fn envelope_core_validation_is_deterministic() {
    let envelope = fixture_envelope();
    let first = envelope.validate_core().expect("first validation");
    let second = envelope.validate_core().expect("second validation");
    assert_eq!(first, second);
}

#[test]
fn envelope_core_source_excludes_adapter_effects() {
    let source = concat!(include_str!("mod.rs"), include_str!("checked.rs"));
    for (prefix, suffix) in [
        ("std", "::fs"),
        ("std", "::net"),
        ("std", "::process"),
        ("std", "::time"),
        ("tokio", "::"),
        ("async", " "),
        ("ir", "oh"),
        ("steel", "_core"),
        ("wasm", "time"),
        ("re", "db"),
    ] {
        let forbidden = format!("{prefix}{suffix}");
        assert!(!source.contains(&forbidden), "envelope core must not contain adapter effect token {forbidden}");
    }
}

// r[verify molten.runtime_spine.admission_and_capability_hardening]
#[test]
fn checked_wrappers_deny_with_the_shell_messages() {
    let oversized_actor = "a".repeat(MAX_ACTOR_ID_BYTES + 1);
    let oversized_capability = "c".repeat(MAX_CAPABILITY_BYTES + 1);
    assert_eq!(ActorId::parse("").expect_err("empty").to_string(), "actor id must not be empty");
    assert_eq!(ActorId::parse(oversized_actor).expect_err("oversized").to_string(), "actor id exceeds 256 bytes");
    assert_eq!(Capability::parse("").expect_err("empty").to_string(), "capability must not be empty");
    assert_eq!(
        Capability::parse(oversized_capability).expect_err("oversized").to_string(),
        "capability exceeds 512 bytes"
    );
    assert_eq!(
        EvidenceRef::parse("not-a-ref").expect_err("bare").shell_display(),
        "invalid harness artifact: content ref must start with blake3:, got not-a-ref"
    );
    assert!(ActorId::parse("actor:alice").is_ok());
}

// r[verify molten.runtime_spine.admission_and_capability_hardening]
#[test]
fn envelope_core_validation_rechecks_version_and_contents() {
    let envelope = fixture_envelope();
    envelope.validate_core().expect("valid envelope");
    let mut wrong_version = envelope.clone();
    wrong_version.version = ENVELOPE_VERSION + 1;
    let error = wrong_version.validate_core().expect_err("unsupported version must deny");
    assert_eq!(error.to_string(), "unsupported envelope version 2, expected 1");
    let mut oversized = envelope;
    oversized.blob_refs = vec![ContentRef::parse(&ref_from_bytes(b"blob")).expect("blob"); 257];
    let error = oversized.validate_core().expect_err("oversized ref list must deny");
    assert_eq!(error.to_string(), "blob refs exceeds 256 items");
}
