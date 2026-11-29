//! The fast-path wire: every message round-trips through its canonical bytes, strict decoding
//! refuses any other schema, arity, label, or byte form, and `frame_sender` names the sender the
//! fast-path listener binds to the authenticated peer before it acknowledges a frame.

type Frame = crate::fabric_consistency::fastpath::shell::FastPathFrame;
type Message = crate::fabric_consistency::fastpath::shell::FastPathMessage;
type Ack = molten_fastpath_core::acceleration::accept::PositionedAcknowledgement;
type Report = molten_fastpath_core::acceleration::recover::RecoveryReport;
type Value = preserves::IOValue;

const FRAME_LABEL: &str = "fastpath-frame-v1";
/// The term encodes as the packed integer `[0xb0, 0x01, 0x7e]`, which no other frame field holds.
const TERM: u64 = 126;
const CANONICAL_TERM: &[u8] = b"\xb0\x01\x7e";
const NON_CANONICAL_TERM: &[u8] = b"\xb0\x02\x00\x7e";
const FENCING_EPOCH: u64 = 2;
const CONFIG_EPOCH: u64 = 3;
const INSTALLED_VIEW: u64 = 5;
const VARIANT_COUNT: usize = 5;

fn frame_from(from: &str, message: Message) -> Frame {
    Frame {
        group_binding_ref: super::test_ref("group-binding"),
        from: from.to_owned(),
        to: "node-b".to_owned(),
        term: TERM,
        fencing_epoch: FENCING_EPOCH,
        config_epoch: CONFIG_EPOCH,
        message,
    }
}

fn frame(message: Message) -> Frame {
    frame_from("node-a", message)
}

/// One message of every variant.
fn messages() -> Vec<Message> {
    let first = super::operation("session-a", 1);
    let second = super::operation("session-b", 2);
    vec![
        Message::Accept {
            operation: Box::new(first.clone()),
            command: super::put(&first, "k1"),
        },
        Message::Acknowledge(Box::new(Ack {
            acknowledgement: molten_fastpath_core::quorate::FastAcknowledgement {
                replica_id: "node-b".to_owned(),
                acceleration_view: 4,
                base_view: 4,
                operation: second.clone(),
            },
            position: 1,
            prefix: vec![first.clone()],
        })),
        Message::RequestReports,
        Message::Report {
            report: Report {
                replica_id: "node-c".to_owned(),
                base_view: 3,
                accepted: vec![first.clone(), second.clone()],
            },
            commands: vec![super::put(&first, "k1"), super::put(&second, "k2")],
        },
        Message::Install { view: INSTALLED_VIEW },
    ]
}

fn encode(frame: &Frame) -> Vec<u8> {
    crate::fabric_consistency::fastpath::shell::encode_frame(frame).expect("canonical frame bytes")
}

fn decode_error(bytes: &[u8]) -> String {
    crate::fabric_consistency::fastpath::shell::decode_frame(bytes)
        .expect_err("strict decoding refuses")
        .to_string()
}

/// The frame header fields in wire order, under `schema`.
fn header(schema: &str) -> Vec<Value> {
    vec![
        crate::preserves_rail::string(schema),
        crate::preserves_rail::string(super::test_ref("group-binding")),
        crate::preserves_rail::string("node-a"),
        crate::preserves_rail::string("node-b"),
        crate::preserves_rail::u64_value(TERM),
        crate::preserves_rail::u64_value(FENCING_EPOCH),
        crate::preserves_rail::u64_value(CONFIG_EPOCH),
    ]
}

fn install(fields: Vec<Value>) -> Value {
    crate::preserves_rail::record("install", fields)
}

fn installed() -> Value {
    install(vec![crate::preserves_rail::u64_value(INSTALLED_VIEW)])
}

fn raw(label: &'static str, fields: Vec<Value>) -> Vec<u8> {
    crate::preserves_rail::canonical_bytes(&crate::preserves_rail::record(label, fields)).expect("raw frame bytes")
}

/// Hand-built frame bytes that differ from a valid frame only in the given schema and message.
fn raw_frame(schema: &str, message: Value) -> Vec<u8> {
    let mut fields = header(schema);
    fields.push(message);
    raw(FRAME_LABEL, fields)
}

fn schema() -> &'static str {
    crate::fabric_consistency::fastpath::shell::FAST_PATH_FRAME_SCHEMA
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn every_message_variant_round_trips_through_canonical_bytes() {
    let messages = messages();
    let variants: std::collections::BTreeSet<String> =
        messages.iter().map(|message| format!("{:?}", std::mem::discriminant(message))).collect();
    assert_eq!(variants.len(), VARIANT_COUNT, "the fixture covers every message variant");
    for message in messages {
        let frame = frame(message);
        let bytes = encode(&frame);
        let decoded = crate::fabric_consistency::fastpath::shell::decode_frame(&bytes).expect("strict decode");
        assert_eq!(decoded, frame);
        assert_eq!(encode(&decoded), bytes, "re-encoding is byte-identical");
    }
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn hand_built_frame_bytes_match_the_encoder() {
    let bytes = raw_frame(schema(), installed());
    assert_eq!(bytes, encode(&frame(Message::Install { view: INSTALLED_VIEW })));
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn decoding_refuses_another_schema_or_frame_label() {
    let schema_error = decode_error(&raw_frame("molten.consensus.fastpath-frame.v2", installed()));
    assert!(schema_error.contains("frame schema"), "{schema_error}");
    let mut fields = header(schema());
    fields.push(installed());
    let label_error = decode_error(&raw("fastpath-frame-v2", fields));
    assert!(label_error.contains("fastpath-frame-v1 record"), "{label_error}");
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn decoding_refuses_a_frame_of_another_arity() {
    let missing_message = decode_error(&raw(FRAME_LABEL, header(schema())));
    assert!(missing_message.contains("fastpath-frame-v1 record"), "{missing_message}");
    let mut fields = header(schema());
    fields.push(installed());
    fields.push(crate::preserves_rail::u64_value(1));
    let extra_field = decode_error(&raw(FRAME_LABEL, fields));
    assert!(extra_field.contains("fastpath-frame-v1 record"), "{extra_field}");
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn decoding_refuses_an_unknown_message_label_or_message_arity() {
    let unknown = crate::preserves_rail::record("propose", vec![crate::preserves_rail::u64_value(INSTALLED_VIEW)]);
    let label_error = decode_error(&raw_frame(schema(), unknown));
    assert!(label_error.contains("unsupported canonical fast-path message"), "{label_error}");
    let two_views = install(vec![crate::preserves_rail::u64_value(1), crate::preserves_rail::u64_value(2)]);
    let arity_error = decode_error(&raw_frame(schema(), two_views));
    assert!(arity_error.contains("unsupported canonical fast-path message"), "{arity_error}");
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn decoding_refuses_trailing_and_non_canonical_bytes() {
    let bytes = encode(&frame(Message::RequestReports));
    let trailing = [bytes.as_slice(), CANONICAL_TERM].concat();
    let trailing_error = decode_error(&trailing);
    assert!(trailing_error.contains("bytes after the value"), "{trailing_error}");
    let at = bytes
        .windows(CANONICAL_TERM.len())
        .position(|window| window == CANONICAL_TERM)
        .expect("encoded term");
    let occurrences = bytes.windows(CANONICAL_TERM.len()).filter(|window| *window == CANONICAL_TERM).count();
    assert_eq!(occurrences, 1, "only the term holds the replaced integer");
    let padded = [&bytes[..at], NON_CANONICAL_TERM, &bytes[at + CANONICAL_TERM.len()..]].concat();
    let error = decode_error(&padded);
    assert!(error.contains("strict canonical Preserves decode failed"), "{error}");
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.fabric_transport.raft_peer_auth_and_isolation]
#[test]
fn frame_sender_names_the_sender_and_content_ref_of_frame_bytes() {
    let from_a = encode(&frame(Message::RequestReports));
    let from_c = encode(&frame_from("node-c", Message::RequestReports));
    let (sender, content_ref) =
        crate::fabric_consistency::fastpath::shell::frame_sender(&from_a).expect("sender of a frame");
    assert_eq!(sender, "node-a");
    assert_eq!(content_ref, crate::preserves_rail::content_ref_from_bytes(&from_a));
    let (other_sender, other_ref) =
        crate::fabric_consistency::fastpath::shell::frame_sender(&from_c).expect("sender of another frame");
    assert_eq!(other_sender, "node-c");
    assert_ne!(other_ref, content_ref);
    let refused = crate::fabric_consistency::fastpath::shell::frame_sender(b"not-a-fast-path-frame");
    assert!(refused.is_err(), "bytes that are not a frame name no sender");
}
