use super::*;

fn ref_from_bytes(bytes: &[u8]) -> String {
    molten_preserves_shell::content_ref_from_bytes(bytes)
}

fn fixture_envelope() -> Envelope {
    let subject = crate::RuntimeValue::string("molten.runtime.local.subject");
    let body = crate::RuntimeValue::string("hello");
    Envelope::new(EnvelopeInput {
        sender: ActorId::parse("actor:alice").expect("actor id"),
        subject,
        body,
        blob_refs: vec![ContentRef::parse(&ref_from_bytes(b"blob-a")).expect("blob ref")],
        capabilities: vec![Capability::parse("send:molten.runtime.local.subject").expect("capability")],
        evidence_refs: vec![EvidenceRef::parse(ref_from_bytes(b"evidence-a")).expect("evidence ref")],
    })
    .expect("envelope")
}

#[test]
fn envelope_dto_round_trips_fields() {
    let envelope = fixture_envelope();
    let dto = envelope.to_dto().expect("dto");
    let json = serde_json::to_string(&dto).expect("json");
    let decoded: EnvelopeDto = serde_json::from_str(&json).expect("decoded dto");
    let round_trip = Envelope::from_dto(decoded).expect("round trip envelope");
    assert_eq!(round_trip.sender, envelope.sender);
    assert_eq!(round_trip.subject.value_ref(), envelope.subject.value_ref());
    assert_eq!(round_trip.body.value_ref(), envelope.body.value_ref());
    assert_eq!(round_trip.blob_refs, envelope.blob_refs);
    assert_eq!(round_trip.capabilities, envelope.capabilities);
    assert_eq!(round_trip.evidence_refs, envelope.evidence_refs);
}

#[test]
fn envelope_dto_rejects_invalid_blob_ref_during_deserialize() {
    let json = r#"{
        "version": 1,
        "sender": "actor:alice",
        "subject_preserves": "\"molten.runtime.local.subject\"",
        "body_preserves": "\"hello\"",
        "blob_refs": ["BLAKE3:not-canonical"],
        "capabilities": ["send:molten.runtime.local.subject"],
        "evidence_refs": []
    }"#;
    let error = serde_json::from_str::<EnvelopeDto>(json).expect_err("invalid blob ref must deny");
    assert!(error.to_string().contains("content ref must start with blake3:"));
}

#[test]
fn equivalent_envelopes_hash_identically_after_dto_boundary() {
    let envelope = fixture_envelope();
    let dto = envelope.to_dto().expect("dto");
    let from_dto = Envelope::from_dto(dto).expect("from dto");
    assert_eq!(from_dto.canonical_hash(), envelope.canonical_hash());
}

#[test]
fn text_parsed_envelopes_canonicalize_to_the_direct_bytes() {
    let direct = fixture_envelope();
    let parse_value = |text: &str| {
        let value = molten_preserves_shell::parse_text(text).expect("text");
        crate::runtime_value(&value).expect("runtime value")
    };
    let parsed = Envelope::new(EnvelopeInput {
        sender: ActorId::parse("actor:alice").expect("actor id"),
        subject: parse_value("\"molten.runtime.local.subject\""),
        body: parse_value("\"hello\""),
        blob_refs: vec![ContentRef::parse(&ref_from_bytes(b"blob-a")).expect("blob ref")],
        capabilities: vec![Capability::parse("send:molten.runtime.local.subject").expect("capability")],
        evidence_refs: vec![EvidenceRef::parse(ref_from_bytes(b"evidence-a")).expect("evidence ref")],
    })
    .expect("parsed envelope");
    assert_eq!(direct.canonical_bytes(), parsed.canonical_bytes());
    assert_eq!(direct.canonical_hash(), ref_from_bytes(&direct.canonical_bytes()));
}

#[test]
fn dto_rejects_an_unsupported_version() {
    let mut dto = fixture_envelope().to_dto().expect("dto");
    dto.version = 2;
    let error = Envelope::from_dto(dto).expect_err("unsupported version must deny");
    assert_eq!(
        error,
        molten_node_host::error::Failure::invalid_harness("unsupported envelope version 2, expected 1")
    );
}

// Replaces the pre-extraction test of the same name. `ContentRef` is now the kernel type, whose
// parser returns the typed `RefError`; the rail parser still renders the `Failure` text of the
// base.
#[test]
fn invalid_content_ref_is_rejected() {
    let error = ContentRef::parse("b3:not-canonical").expect_err("invalid ref");
    assert_eq!(error, molten_preserves_core::identity::RefError::MissingPrefix);
    assert_eq!(error.to_string(), "content ref must start with blake3:");
    let rail = RailContentRef::parse("b3:not-canonical").expect_err("invalid rail ref");
    assert_eq!(
        rail.to_string(),
        "invalid harness artifact: content ref must start with blake3:, got b3:not-canonical"
    );
}

struct DtoJsonSpec<'a> {
    sender: &'a str,
    capability: &'a str,
    evidence_ref: &'a str,
}

fn dto_json(spec: DtoJsonSpec<'_>) -> String {
    serde_json::json!({
        "version": 1,
        "sender": spec.sender,
        "subject_preserves": "\"molten.runtime.local.subject\"",
        "body_preserves": "\"hello\"",
        "blob_refs": [],
        "capabilities": [spec.capability],
        "evidence_refs": [spec.evidence_ref],
    })
    .to_string()
}

// r[verify molten.runtime_spine.admission_and_capability_hardening]
#[test]
fn envelope_wrappers_deserialize_only_through_checked_parsers() {
    let evidence = ref_from_bytes(b"evidence-a");
    let valid = serde_json::from_str::<EnvelopeDto>(&dto_json(DtoJsonSpec {
        sender: "actor:alice",
        capability: "send:subject",
        evidence_ref: &evidence,
    }))
    .expect("valid wrappers deserialize");
    assert_eq!(valid.sender.as_str(), "actor:alice");

    let oversized_actor = "a".repeat(257);
    let oversized_capability = "c".repeat(513);
    for (json, expected) in [
        (
            dto_json(DtoJsonSpec {
                sender: "",
                capability: "send:subject",
                evidence_ref: &evidence,
            }),
            "invalid harness artifact: actor id must not be empty",
        ),
        (
            dto_json(DtoJsonSpec {
                sender: &oversized_actor,
                capability: "send:subject",
                evidence_ref: &evidence,
            }),
            "actor id exceeds",
        ),
        (
            dto_json(DtoJsonSpec {
                sender: "actor:alice",
                capability: "",
                evidence_ref: &evidence,
            }),
            "capability must not be empty",
        ),
        (
            dto_json(DtoJsonSpec {
                sender: "actor:alice",
                capability: &oversized_capability,
                evidence_ref: &evidence,
            }),
            "capability exceeds",
        ),
        (
            dto_json(DtoJsonSpec {
                sender: "actor:alice",
                capability: "send:subject",
                evidence_ref: "not-a-ref",
            }),
            "content ref must start with blake3:",
        ),
    ] {
        let error = serde_json::from_str::<EnvelopeDto>(&json).expect_err("unchecked wrapper must deny");
        assert!(error.to_string().contains(expected), "{error} lacks {expected}");
    }
    assert!(serde_json::from_str::<ActorId>("\"\"").is_err());
    assert!(serde_json::from_str::<Capability>("\"\"").is_err());
    assert!(serde_json::from_str::<EvidenceRef>("\"blake3:short\"").is_err());
}
