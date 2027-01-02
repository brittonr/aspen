/// Returns `true` iff `value` is an exact 64-character lowercase hexadecimal BLAKE3 digest.
#[must_use]
pub fn is_canonical_blake3_hex(value: &str) -> bool {
    value.len() == molten_preserves_core::identity::BLAKE3_HEX_LEN
        && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Inputs pinned into the deterministic BLAKE3 trace recipe digest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TraceRecipeInput<'a> {
    pub initial_state_hash: &'a str,
    pub policy_tree_hash: &'a str,
    pub handler_profile_hash: &'a str,
    pub effect_log_hash: &'a str,
}

/// Compute the deterministic BLAKE3 recipe digest pinning initial state, policy tree,
/// handler profile, and effect log hashes.
#[must_use]
pub fn compute_trace_recipe_digest(input: &TraceRecipeInput<'_>) -> String {
    let mut frame = CanonicalFrame::new(super::MOLTEN_TRACE_RECIPE_DOMAIN_V1);
    frame.text(molten_preserves_shell::FieldLabel("initial_state_hash"), input.initial_state_hash);
    frame.text(molten_preserves_shell::FieldLabel("policy_tree_hash"), input.policy_tree_hash);
    frame.text(molten_preserves_shell::FieldLabel("handler_profile_hash"), input.handler_profile_hash);
    frame.text(molten_preserves_shell::FieldLabel("effect_log_hash"), input.effect_log_hash);
    frame.finish_hex()
}

/// Compute the deterministic BLAKE3 tool-closure digest pinning the handler profile hash.
#[must_use]
pub fn compute_tool_closure_digest(handler_profile_hash: &str) -> String {
    let mut frame = CanonicalFrame::new(super::MOLTEN_TRACE_TOOL_CLOSURE_DOMAIN_V1);
    frame.text(molten_preserves_shell::FieldLabel("handler_profile_hash"), handler_profile_hash);
    frame.finish_hex()
}

/// Wire inputs for computing a `mantle.vcs.commit-derivation.v1` `drv_id`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MantleCommitDerivationInput<'a> {
    pub schema_version: &'a str,
    pub parent_tree_ids: &'a [String],
    pub mode: &'a str,
    pub recipe_digest: &'a str,
    pub tool_closure_digest: &'a str,
}

/// Compute the exact wire-compatible `mantle.vcs.commit-derivation.v1` `drv_id`
/// (64-char lowercase BLAKE3 hex) for a hermetic recipe derivation.
#[must_use]
pub fn compute_mantle_commit_derivation_id(input: &MantleCommitDerivationInput<'_>) -> String {
    let mut frame = CanonicalFrame::new(super::COMMIT_DERIVATION_DOMAIN_V1);
    frame.text(molten_preserves_shell::FieldLabel("schema_version"), input.schema_version);
    frame.count("parent_tree_id_count", input.parent_tree_ids.len());
    for parent in input.parent_tree_ids {
        frame.text(molten_preserves_shell::FieldLabel("parent_tree_id"), parent);
    }
    frame.text(molten_preserves_shell::FieldLabel("mode"), input.mode);
    frame.text(molten_preserves_shell::FieldLabel("recipe_digest"), input.recipe_digest);
    frame.text(molten_preserves_shell::FieldLabel("tool_closure_digest"), input.tool_closure_digest);
    frame.bytes("has_fod_provenance", &[0]);
    frame.finish_hex()
}

pub(super) fn validate_blake3_hex(
    field: molten_preserves_shell::FieldLabel<'static>,
    value: &str,
) -> Result<(), super::fault::TraceDerivationError> {
    if is_canonical_blake3_hex(value) {
        Ok(())
    } else {
        Err(super::fault::TraceDerivationError::InvalidDigest {
            field: field.0,
            value: value.to_string(),
        })
    }
}

pub(super) fn strip_content_ref(
    field: molten_preserves_shell::FieldLabel<'static>,
    reference: &str,
) -> Result<String, super::fault::TraceDerivationError> {
    molten_preserves_core::identity::ref_digest(reference).map(ToString::to_string).map_err(|_| {
        super::fault::TraceDerivationError::InvalidDigest {
            field: field.0,
            value: reference.to_string(),
        }
    })
}

pub(super) fn validate_parent_tree_ids(parent_tree_ids: &[String]) -> Result<(), super::fault::TraceDerivationError> {
    if parent_tree_ids.len() > super::MAX_TRACE_PARENT_TREES {
        return Err(super::fault::TraceDerivationError::ParentLimitExceeded {
            count: parent_tree_ids.len(),
            max: super::MAX_TRACE_PARENT_TREES,
        });
    }
    let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for parent in parent_tree_ids {
        validate_blake3_hex(molten_preserves_shell::FieldLabel("parent_tree_ids"), parent)?;
        if !seen.insert(parent.as_str()) {
            return Err(super::fault::TraceDerivationError::DuplicateParentTreeId { digest: parent.clone() });
        }
    }
    let mut previous: Option<&str> = None;
    for parent in parent_tree_ids {
        if previous.is_some_and(|prev| prev >= parent.as_str()) {
            return Err(super::fault::TraceDerivationError::UnsortedParentTreeIds);
        }
        previous = Some(parent.as_str());
    }
    debug_assert!(parent_tree_ids.len() <= super::MAX_TRACE_PARENT_TREES);
    debug_assert_eq!(seen.len(), parent_tree_ids.len());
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

    fn text(&mut self, label: molten_preserves_shell::FieldLabel<'_>, value: &str) {
        self.bytes(label.0, value.as_bytes());
    }

    fn count(&mut self, label: &str, count: usize) {
        let encoded = usize_to_u64(count);
        self.bytes(label, &encoded.to_le_bytes());
    }

    fn part(&mut self, value: &[u8]) {
        let length_bytes = usize_to_u64(value.len());
        self.bytes.extend_from_slice(&length_bytes.to_le_bytes());
        self.bytes.extend_from_slice(value);
    }

    fn finish_hex(self) -> String {
        molten_preserves_core::identity::ContentRef::of_bytes(&self.bytes).hex().to_string()
    }
}

/// Losslessly widen `usize` to `u64`, statically enforced at compile time (`usize::BITS <= 64`).
const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}
