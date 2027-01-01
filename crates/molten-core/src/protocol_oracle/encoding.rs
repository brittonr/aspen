// Canonical Preserves values for protocol projections.
//
// The subset the protocol oracle needs: signed integers, strings, byte
// strings, symbols, records with symbol labels, and sequences. The encoding is
// the canonical Preserves packed binary form: integers are minimal big-endian
// two's complement, lengths are base-128 varints, and records and sequences
// end with the end tag. No sets or dictionaries are produced, so no ordering
// rule beyond construction order applies; callers sort where order matters.

use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// One canonical value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CanonicalValue {
    Integer(i128),
    String(String),
    Bytes(Vec<u8>),
    Symbol(String),
    Record { label: String, fields: Vec<CanonicalValue> },
    Sequence(Vec<CanonicalValue>),
}

const TAG_END: u8 = 0x84;
const TAG_SIGNED_INTEGER: u8 = 0xb0;
const TAG_STRING: u8 = 0xb1;
const TAG_BYTE_STRING: u8 = 0xb2;
const TAG_SYMBOL: u8 = 0xb3;
const TAG_RECORD: u8 = 0xb4;
const TAG_SEQUENCE: u8 = 0xb5;
const VARINT_PAYLOAD_BITS: u32 = 7;
const VARINT_CONTINUATION: u8 = 0x80;
const VARINT_PAYLOAD_MASK: u8 = 0x7f;

impl CanonicalValue {
    pub fn symbol(value: &str) -> Self {
        Self::Symbol(value.to_owned())
    }

    pub fn string(value: &str) -> Self {
        Self::String(value.to_owned())
    }

    pub fn unsigned(value: u64) -> Self {
        Self::Integer(i128::from(value))
    }

    pub fn record(label: &str, fields: Vec<Self>) -> Self {
        Self::Record {
            label: label.to_owned(),
            fields,
        }
    }

    /// An optional value: `<none>` or `<some value>`.
    pub fn optional(value: Option<Self>) -> Self {
        match value {
            None => Self::record("none", Vec::new()),
            Some(value) => Self::record("some", vec![value]),
        }
    }
}

/// Encode a value in canonical Preserves packed binary form.
// r[impl molten.fabric_simulation.protocol_projection]
pub fn encode_canonical(value: &CanonicalValue) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(64);
    write_value(&mut bytes, value);
    bytes
}

/// A domain-separated BLAKE3 ref over canonical bytes.
pub fn domain_ref(domain: &str, bytes: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(bytes);
    format!("blake3:{}", hasher.finalize().to_hex())
}

/// Whether a value is a `blake3:` ref with 64 lowercase hexadecimal digits.
pub fn is_content_ref(value: &str) -> bool {
    crate::shared::is_canonical_blake3_ref(value)
}

/// One pending encoder step: a value to open, or the end tag that closes a record or sequence.
#[octet::sealed_enum]
enum Pending<'a> {
    Open(&'a CanonicalValue),
    Close,
}

/// Encode depth-first without recursion. The explicit stack holds one entry per unwritten node or
/// unclosed container of `value`, so the value's own size bounds it.
fn write_value(bytes: &mut impl VecSink<u8>, value: &CanonicalValue) {
    let mut pending = vec![Pending::Open(value)];
    while let Some(step) = pending.pop() {
        match step {
            Pending::Close => bytes.push_item(TAG_END),
            Pending::Open(value) => open_value(bytes, value, &mut pending),
        }
    }
}

/// Write a value's leading bytes. A record or sequence schedules its children in order, then its
/// end tag: the stack pops the reversed children first.
fn open_value<'a>(bytes: &mut impl VecSink<u8>, value: &'a CanonicalValue, pending: &mut impl VecSink<Pending<'a>>) {
    match value {
        CanonicalValue::Integer(integer) => write_atom(bytes, TAG_SIGNED_INTEGER, &minimal_twos_complement(*integer)),
        CanonicalValue::String(text) => write_atom(bytes, TAG_STRING, text.as_bytes()),
        CanonicalValue::Bytes(raw) => write_atom(bytes, TAG_BYTE_STRING, raw),
        CanonicalValue::Symbol(name) => write_atom(bytes, TAG_SYMBOL, name.as_bytes()),
        CanonicalValue::Record { label, fields } => {
            bytes.push_item(TAG_RECORD);
            write_atom(bytes, TAG_SYMBOL, label.as_bytes());
            pending.push_item(Pending::Close);
            pending.extend_items(fields.iter().rev().map(Pending::Open));
        }
        CanonicalValue::Sequence(items) => {
            bytes.push_item(TAG_SEQUENCE);
            pending.push_item(Pending::Close);
            pending.extend_items(items.iter().rev().map(Pending::Open));
        }
    }
}

fn write_atom(bytes: &mut impl VecSink<u8>, tag: u8, payload: &[u8]) {
    bytes.push_item(tag);
    let mut remaining_bytes = payload.len();
    loop {
        let low = remaining_bytes.to_le_bytes()[0] & VARINT_PAYLOAD_MASK;
        remaining_bytes >>= VARINT_PAYLOAD_BITS;
        if remaining_bytes == 0 {
            bytes.push_item(low);
            break;
        }
        bytes.push_item(low | VARINT_CONTINUATION);
    }
    bytes.extend_cloned_items(payload);
}

/// The shortest big-endian two's complement form; zero is empty.
fn minimal_twos_complement(value: i128) -> Vec<u8> {
    if value == 0 {
        return Vec::new();
    }
    let full = value.to_be_bytes();
    let mut start = 0usize;
    while start.saturating_add(1) < full.len() {
        let (current, next) = (full[start], full[start.saturating_add(1)]);
        let is_redundant = (current == 0x00 && next & 0x80 == 0) || (current == 0xff && next & 0x80 != 0);
        if !is_redundant {
            break;
        }
        start = start.saturating_add(1);
    }
    full[start..].to_vec()
}
