use std::collections::BTreeSet;

use molten_preserves_core::identity::BLAKE3_HEX_LEN;
use molten_preserves_core::identity::ContentRef;
use molten_preserves_core::identity::ref_digest;

use super::COMMIT_DERIVATION_DOMAIN_V1;
use super::MAX_TRACE_PARENT_TREES;
use super::MOLTEN_TRACE_RECIPE_DOMAIN_V1;
use super::MOLTEN_TRACE_TOOL_CLOSURE_DOMAIN_V1;
use super::error::TraceDerivationError;

/// Returns `true` iff `value` is an exact 64-character lowercase hexadecimal BLAKE3 digest.
#[must_use]
pub fn is_canonical_blake3_hex(value: &str) -> bool {
    value.len() == BLAKE3_HEX_LEN && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Compute the deterministic BLAKE3 recipe digest pinning initial state, policy tree,
/// handler profile, and effect log hashes.
#[must_use]
pub fn compute_trace_recipe_digest(
    initial_state_hash: &str,
    policy_tree_hash: &str,
    handler_profile_hash: &str,
    effect_log_hash: &str,
) -> String {
    let mut frame = CanonicalFrame::new(MOLTEN_TRACE_RECIPE_DOMAIN_V1);
    frame.text("initial_state_hash", initial_state_hash);
    frame.text("policy_tree_hash", policy_tree_hash);
    frame.text("handler_profile_hash", handler_profile_hash);
    frame.text("effect_log_hash", effect_log_hash);
    frame.finish_hex()
}

/// Compute the deterministic BLAKE3 tool-closure digest pinning the handler profile hash.
#[must_use]
pub fn compute_tool_closure_digest(handler_profile_hash: &str) -> String {
    let mut frame = CanonicalFrame::new(MOLTEN_TRACE_TOOL_CLOSURE_DOMAIN_V1);
    frame.text("handler_profile_hash", handler_profile_hash);
    frame.finish_hex()
}

/// Compute the exact wire-compatible `mantle.vcs.commit-derivation.v1` `drv_id`
/// (64-char lowercase BLAKE3 hex) for a hermetic recipe derivation.
#[must_use]
pub fn compute_mantle_commit_derivation_id(
    schema_version: &str,
    parent_tree_ids: &[String],
    mode: &str,
    recipe_digest: &str,
    tool_closure_digest: &str,
) -> String {
    let mut frame = CanonicalFrame::new(COMMIT_DERIVATION_DOMAIN_V1);
    frame.text("schema_version", schema_version);
    frame.count("parent_tree_id_count", parent_tree_ids.len());
    for parent in parent_tree_ids {
        frame.text("parent_tree_id", parent);
    }
    frame.text("mode", mode);
    frame.text("recipe_digest", recipe_digest);
    frame.text("tool_closure_digest", tool_closure_digest);
    frame.bytes("has_fod_provenance", &[0]);
    frame.finish_hex()
}

pub(super) fn validate_blake3_hex(field: &'static str, value: &str) -> Result<(), TraceDerivationError> {
    if is_canonical_blake3_hex(value) {
        Ok(())
    } else {
        Err(TraceDerivationError::InvalidDigest {
            field,
            value: value.to_string(),
        })
    }
}

pub(super) fn strip_content_ref(field: &'static str, reference: &str) -> Result<String, TraceDerivationError> {
    ref_digest(reference).map(ToString::to_string).map_err(|_| TraceDerivationError::InvalidDigest {
        field,
        value: reference.to_string(),
    })
}

pub(super) fn validate_parent_tree_ids(parent_tree_ids: &[String]) -> Result<(), TraceDerivationError> {
    if parent_tree_ids.len() > MAX_TRACE_PARENT_TREES {
        return Err(TraceDerivationError::ParentLimitExceeded {
            count: parent_tree_ids.len(),
            max: MAX_TRACE_PARENT_TREES,
        });
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for parent in parent_tree_ids {
        validate_blake3_hex("parent_tree_ids", parent)?;
        if !seen.insert(parent.as_str()) {
            return Err(TraceDerivationError::DuplicateParentTreeId { digest: parent.clone() });
        }
    }
    let mut previous: Option<&str> = None;
    for parent in parent_tree_ids {
        if previous.is_some_and(|prev| prev >= parent.as_str()) {
            return Err(TraceDerivationError::UnsortedParentTreeIds);
        }
        previous = Some(parent.as_str());
    }
    Ok(())
}

/// Canonical length-prefixed framing matching `mantle-build-contract`'s `CanonicalFrame`.
struct CanonicalFrame {
    bytes: Vec<u8>,
}

impl CanonicalFrame {
    fn new(domain: &str) -> Self {
        Self {
            bytes: domain.as_bytes().to_vec(),
        }
    }

    fn bytes(&mut self, label: &str, value: &[u8]) {
        self.part(label.as_bytes());
        self.part(value);
    }

    fn text(&mut self, label: &str, value: &str) {
        self.bytes(label, value.as_bytes());
    }

    fn count(&mut self, label: &str, count: usize) {
        let encoded = usize_to_u64(count);
        self.bytes(label, &encoded.to_le_bytes());
    }

    fn part(&mut self, value: &[u8]) {
        let length = usize_to_u64(value.len());
        self.bytes.extend_from_slice(&length.to_le_bytes());
        self.bytes.extend_from_slice(value);
    }

    fn finish_hex(self) -> String {
        ContentRef::of_bytes(&self.bytes).hex().to_string()
    }
}

/// Losslessly widen `usize` to `u64`, statically enforced at compile time (`usize::BITS <= 64`).
const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}
