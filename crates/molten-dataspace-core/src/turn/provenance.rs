//! Actor incarnation identity and cross-node causal parent references for committed turns.
//!
//! Binds optional causal index metadata into `RuntimeTurnCause` and `TurnCommitted` canonical
//! records without altering the canonical bytes of legacy unindexed causes or turns.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::causality::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) const ACTOR_INCARNATION_LABEL: &str = "actor-incarnation-v1";
pub(crate) const CAUSAL_PARENT_REF_LABEL: &str = "causal-parent-ref-v1";
const BLAKE3_PREFIX: &str = "blake3:";
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Exact byte width of a compact cross-node causal parent reference.
pub const CAUSAL_PARENT_REF_BYTES: u32 = 32;
/// Maximum byte length of an actor incarnation identifier token.
pub const MAX_ACTOR_INCARNATION_BYTES: u32 = 128;

/// Identity of one actor incarnation executing a committed turn.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorIncarnation {
    incarnation_id: String,
    generation: u64,
}

impl ActorIncarnation {
    /// Construct and validate an actor incarnation identity.
    pub fn new(incarnation_id: &str, generation: u64) -> Result<Self, RuntimeCauseIssue> {
        if incarnation_id.is_empty() {
            return Err(RuntimeCauseIssue::EmptyActorIncarnation);
        }
        let is_too_long = u32::try_from(incarnation_id.len()).is_err_and(|_| true)
            || u32::try_from(incarnation_id.len()).is_ok_and(|actual| actual > MAX_ACTOR_INCARNATION_BYTES);
        if is_too_long {
            return Err(RuntimeCauseIssue::ActorIncarnationTooLong {
                maximum: MAX_ACTOR_INCARNATION_BYTES,
            });
        }
        if !valid_incarnation_token(incarnation_id) {
            return Err(RuntimeCauseIssue::MalformedActorIncarnation(incarnation_id.to_string()));
        }
        Ok(Self {
            incarnation_id: incarnation_id.to_string(),
            generation,
        })
    }

    pub fn incarnation_id(&self) -> &str {
        &self.incarnation_id
    }

    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Canonical Preserves record for this actor incarnation.
    pub fn to_value(&self) -> PackedValue {
        record(ACTOR_INCARNATION_LABEL, vec![string(&self.incarnation_id), u64_value(self.generation)])
    }

    /// Decode and validate one actor incarnation record.
    pub fn from_value(value: &PackedValue) -> Result<Self, RuntimeCauseIssue> {
        let fields = crate::packed::symbol_record_any(value, ACTOR_INCARNATION_LABEL)
            .ok_or_else(|| RuntimeCauseIssue::MalformedActorIncarnation("record label mismatch".to_string()))?;
        if fields.len() != 2 {
            return Err(RuntimeCauseIssue::MalformedActorIncarnation(format!(
                "expected 2 fields, got {}",
                fields.len()
            )));
        }
        let incarnation_id = fields[0]
            .as_str()
            .ok_or_else(|| RuntimeCauseIssue::MalformedActorIncarnation("incarnation id is unreadable".to_string()))?;
        let generation = crate::packed::as_u64(&fields[1])
            .and_then(Result::ok)
            .ok_or_else(|| RuntimeCauseIssue::MalformedActorIncarnation("generation is unreadable".to_string()))?;
        Self::new(incarnation_id, generation)
    }
}

/// Compact 32-byte canonical cross-node causal parent reference.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CausalParentRef([u8; 32]);

impl CausalParentRef {
    /// Validate and wrap 32 canonical correlation bytes (rejecting all-zero digests fail-closed).
    pub fn from_bytes(bytes: [u8; 32]) -> Result<Self, RuntimeCauseIssue> {
        if bytes.iter().all(|byte| *byte == 0) {
            return Err(RuntimeCauseIssue::ZeroCausalParentRef);
        }
        Ok(Self(bytes))
    }

    /// Validate and copy a 32-byte slice.
    pub fn from_slice(slice: &[u8]) -> Result<Self, RuntimeCauseIssue> {
        let bytes: [u8; 32] = slice.try_into().map_err(|_| RuntimeCauseIssue::InvalidCausalParentRefLength {
            expected: CAUSAL_PARENT_REF_BYTES,
        })?;
        Self::from_bytes(bytes)
    }

    /// Parse 64 lowercase hexadecimal characters into a `CausalParentRef`.
    pub fn parse_hex(hex: &str) -> Result<Self, RuntimeCauseIssue> {
        let raw = hex.as_bytes();
        let len = raw.len();
        if len != 64 {
            return Err(RuntimeCauseIssue::MalformedCausalParentRef(format!("expected 64 hex chars, got {len}")));
        }
        let mut out = [0_u8; 32];
        let mut has_bad_hex = false;
        for (slot, pair) in out.iter_mut().zip(raw.chunks_exact(2)) {
            match decode_lower_hex_nibble(pair[0]).zip(decode_lower_hex_nibble(pair[1])) {
                Some((high, low)) => *slot = (high << 4) | low,
                None => has_bad_hex = true,
            }
        }
        if has_bad_hex {
            return Err(RuntimeCauseIssue::MalformedCausalParentRef("non-hex character".to_string()));
        }
        Self::from_bytes(out)
    }

    /// Parse a canonical `"blake3:<64-lowercase-hex>"` reference string.
    pub fn parse_content_ref(reference: &str) -> Result<Self, RuntimeCauseIssue> {
        let hex = reference
            .strip_prefix(BLAKE3_PREFIX)
            .ok_or_else(|| RuntimeCauseIssue::MalformedCausalParentRef("missing blake3: prefix".to_string()))?;
        Self::parse_hex(hex)
    }

    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        encode_lower_hex(&self.0)
    }

    pub fn to_content_ref(&self) -> String {
        format!("{BLAKE3_PREFIX}{}", self.to_hex())
    }

    /// Format a W3C `traceparent` header (`00-<16-byte-trace-id>-<8-byte-parent-id>-<flags>`).
    pub fn to_w3c_traceparent(&self, sampling: super::TraceSampling) -> Result<String, RuntimeCauseIssue> {
        let (trace_bytes, parent_bytes) = (&self.0[0..16], &self.0[16..24]);
        if trace_bytes.iter().all(|byte| *byte == 0) || parent_bytes.iter().all(|byte| *byte == 0) {
            return Err(RuntimeCauseIssue::InvalidW3cTraceParent);
        }
        let flags = sampling.flags_str();
        Ok(format!("00-{}-{}-{flags}", encode_lower_hex(trace_bytes), encode_lower_hex(parent_bytes)))
    }

    /// Canonical Preserves record for this cross-node causal parent reference.
    pub fn to_value(&self) -> PackedValue {
        record(CAUSAL_PARENT_REF_LABEL, vec![string(self.to_content_ref())])
    }

    /// Decode and validate one cross-node causal parent reference record.
    pub fn from_value(value: &PackedValue) -> Result<Self, RuntimeCauseIssue> {
        let fields = crate::packed::symbol_record_any(value, CAUSAL_PARENT_REF_LABEL)
            .ok_or_else(|| RuntimeCauseIssue::MalformedCausalParentRef("record label mismatch".to_string()))?;
        if fields.len() != 1 {
            return Err(RuntimeCauseIssue::MalformedCausalParentRef(format!("expected 1 field, got {}", fields.len())));
        }
        let text = fields[0]
            .as_str()
            .ok_or_else(|| RuntimeCauseIssue::MalformedCausalParentRef("ref text is unreadable".to_string()))?;
        Self::parse_content_ref(text)
    }
}

/// Optional causal index metadata bound to a committed turn cause.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TurnCausalIndex {
    pub actor_incarnation: Option<ActorIncarnation>,
    pub causal_parent_ref: Option<CausalParentRef>,
}

impl TurnCausalIndex {
    pub const fn is_empty(&self) -> bool {
        self.actor_incarnation.is_none() && self.causal_parent_ref.is_none()
    }
}

/// A closed turn cause bound to non-empty actor incarnation and/or cross-node causal parent
/// metadata.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedTurnCause {
    cause: RuntimeTurnCause,
    index: TurnCausalIndex,
}

impl IndexedTurnCause {
    /// Bind a base cause to at least one causal index field, refusing nested or empty wrappers.
    pub fn new(cause: RuntimeTurnCause, index: TurnCausalIndex) -> Result<Self, RuntimeCauseIssue> {
        if matches!(cause, RuntimeTurnCause::Indexed(_)) {
            return Err(RuntimeCauseIssue::NestedCausalIndex);
        }
        if index.is_empty() {
            return Err(RuntimeCauseIssue::EmptyCausalIndex);
        }
        if let RuntimeTurnCause::External { description } = &cause
            && description.len() > MAX_CAUSE_DESCRIPTION_BYTES
        {
            return Err(RuntimeCauseIssue::DescriptionTooLong {
                actual: description.len(),
                maximum: MAX_CAUSE_DESCRIPTION_BYTES,
            });
        }
        Ok(Self { cause, index })
    }

    pub const fn base_cause(&self) -> &RuntimeTurnCause {
        &self.cause
    }

    pub const fn index(&self) -> &TurnCausalIndex {
        &self.index
    }
}

/// Canonical indexed view of one committed turn event.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CausalTurnEntry {
    pub turn_ref: String,
    pub actor: String,
    pub cause_kind: String,
    pub actor_incarnation: Option<ActorIncarnation>,
    pub causal_parent_ref: Option<CausalParentRef>,
    pub event_refs: Vec<String>,
}

/// Decode trailing optional `<actor-incarnation-v1 ...>` and `<causal-parent-ref-v1 ...>` fields.
pub(crate) fn decode_trailing_causal_index(trailing: &[PackedValue]) -> Result<TurnCausalIndex, RuntimeCauseIssue> {
    let mut actor_incarnation: Option<ActorIncarnation> = None;
    let mut causal_parent_ref: Option<CausalParentRef> = None;
    for field in trailing {
        if crate::packed::symbol_record_any(field, ACTOR_INCARNATION_LABEL).is_some() {
            if actor_incarnation.is_some() || causal_parent_ref.is_some() {
                return Err(RuntimeCauseIssue::MalformedCause(
                    "actor incarnation must appear once before causal parent ref".to_string(),
                ));
            }
            actor_incarnation = Some(ActorIncarnation::from_value(field)?);
        } else if crate::packed::symbol_record_any(field, CAUSAL_PARENT_REF_LABEL).is_some() {
            if causal_parent_ref.is_some() {
                return Err(RuntimeCauseIssue::MalformedCause("duplicate causal parent ref in turn cause".to_string()));
            }
            causal_parent_ref = Some(CausalParentRef::from_value(field)?);
        } else {
            return Err(RuntimeCauseIssue::MalformedCause(
                "unexpected trailing field in turn cause record".to_string(),
            ));
        }
    }
    let index = TurnCausalIndex {
        actor_incarnation,
        causal_parent_ref,
    };
    if index.is_empty() {
        return Err(RuntimeCauseIssue::EmptyCausalIndex);
    }
    debug_assert!(!index.is_empty());
    debug_assert!(!trailing.is_empty());
    Ok(index)
}

fn valid_incarnation_token(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/'))
}

fn decode_lower_hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Some((byte.saturating_sub(b'a')).saturating_add(10)),
        _ => None,
    }
}

fn encode_lower_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        out.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}
