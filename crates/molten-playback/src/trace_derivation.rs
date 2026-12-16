//! Wire-compatible `mantle.vcs.commit-derivation.v1` encoding for Molten
//! vat/dataspace replay logs.
//!
//! Each derivation pins `(initial_state_hash, policy_tree_hash,
//! handler_profile_hash, effect_log_hash)` into canonical `recipe_digest` and
//! `tool_closure_digest` inputs and computes the exact domain-separated BLAKE3
//! `derivation_id` defined by `mantle.vcs.commit-derivation.v1`.

use std::collections::BTreeSet;
use std::fmt;

use molten_preserves_core::identity::BLAKE3_HEX_LEN;
use molten_preserves_core::identity::ContentRef;
use molten_preserves_core::identity::ref_digest;

use super::IoValue;
use super::record;
use super::record_string_value;
use super::require_schema_value;
use super::sequence;
use super::string;
use super::value_to_iovalue;

/// Wire schema version matching `mantle.vcs.commit-derivation.v1`.
pub const COMMIT_DERIVATION_SCHEMA_V1: &str = "mantle.vcs.commit-derivation.v1";

/// Domain-separation tag matching `mantle.vcs.commit-derivation.v1`.
pub const COMMIT_DERIVATION_DOMAIN_V1: &str = "mantle.vcs.commit-derivation.v1";

/// Execution mode label emitted on the Mantle commit-derivation wire format.
pub const MOLTEN_TRACE_DERIVATION_MODE: &str = "hermetic_recipe";

/// Domain tag for the canonical recipe digest binding initial state, policy tree, and effect log.
pub const MOLTEN_TRACE_RECIPE_DOMAIN_V1: &str = "aspen.molten-trace-recipe.v1";

/// Domain tag for the canonical tool-closure digest binding the handler profile.
pub const MOLTEN_TRACE_TOOL_CLOSURE_DOMAIN_V1: &str = "aspen.molten-trace-tool-closure.v1";

/// Maximum parent tree digests admitted in a single derivation.
pub const MAX_TRACE_PARENT_TREES: usize = 256;

/// Fail-closed validation and decoding errors for [`MoltenTraceDerivationV1`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TraceDerivationError {
    UnsupportedSchemaVersion { version: String },
    UnsupportedMode { mode: String },
    InvalidDigest { field: &'static str, value: String },
    ParentLimitExceeded { count: usize, max: usize },
    DuplicateParentTreeId { digest: String },
    UnsortedParentTreeIds,
    RecipeDigestMismatch { expected: String, actual: String },
    ToolClosureDigestMismatch { expected: String, actual: String },
    DerivationIdMismatch { expected: String, actual: String },
    InvalidPreservesEncoding { message: String },
}

impl fmt::Display for TraceDerivationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion { version } => {
                write!(f, "unsupported commit derivation schema version: {version}")
            }
            Self::UnsupportedMode { mode } => {
                write!(f, "unsupported Molten trace derivation mode: {mode}")
            }
            Self::InvalidDigest { field, value } => {
                write!(
                    f,
                    "{field} must be a canonical 64-char lowercase BLAKE3 hex digest, got '{value}'"
                )
            }
            Self::ParentLimitExceeded { count, max } => {
                write!(f, "parent_tree_ids count {count} exceeds maximum {max}")
            }
            Self::DuplicateParentTreeId { digest } => {
                write!(f, "duplicate parent_tree_id '{digest}'")
            }
            Self::UnsortedParentTreeIds => {
                write!(f, "parent_tree_ids must be sorted ascending without duplicates")
            }
            Self::RecipeDigestMismatch { expected, actual } => {
                write!(f, "recipe_digest mismatch: expected {expected}, computed {actual}")
            }
            Self::ToolClosureDigestMismatch { expected, actual } => {
                write!(f, "tool_closure_digest mismatch: expected {expected}, computed {actual}")
            }
            Self::DerivationIdMismatch { expected, actual } => {
                write!(f, "derivation_id mismatch: expected {expected}, computed {actual}")
            }
            Self::InvalidPreservesEncoding { message } => {
                write!(f, "invalid Preserves trace derivation encoding: {message}")
            }
        }
    }
}

impl std::error::Error for TraceDerivationError {}

/// Wire-compatible `mantle.vcs.commit-derivation.v1` record for a Molten vat/dataspace replay log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MoltenTraceDerivationV1 {
    pub schema_version: String,
    pub parent_tree_ids: Vec<String>,
    pub mode: String,
    pub initial_state_hash: String,
    pub policy_tree_hash: String,
    pub handler_profile_hash: String,
    pub effect_log_hash: String,
    pub recipe_digest: String,
    pub tool_closure_digest: String,
    pub derivation_id: String,
}

impl MoltenTraceDerivationV1 {
    /// Construct and seal a linear `MoltenTraceDerivationV1` whose single parent tree is
    /// `initial_state_hash`.
    pub fn new(
        initial_state_hash: impl Into<String>,
        policy_tree_hash: impl Into<String>,
        handler_profile_hash: impl Into<String>,
        effect_log_hash: impl Into<String>,
    ) -> Result<Self, TraceDerivationError> {
        let initial_state_hash = initial_state_hash.into();
        let parent_tree_ids = vec![initial_state_hash.clone()];
        Self::with_parent_tree_ids(
            parent_tree_ids,
            initial_state_hash,
            policy_tree_hash,
            handler_profile_hash,
            effect_log_hash,
        )
    }

    /// Construct and seal a `MoltenTraceDerivationV1` with explicit sorted parent tree digests
    /// (0 = root, 1 = linear, >=2 = merge).
    pub fn with_parent_tree_ids(
        parent_tree_ids: Vec<String>,
        initial_state_hash: impl Into<String>,
        policy_tree_hash: impl Into<String>,
        handler_profile_hash: impl Into<String>,
        effect_log_hash: impl Into<String>,
    ) -> Result<Self, TraceDerivationError> {
        let initial_state_hash = initial_state_hash.into();
        let policy_tree_hash = policy_tree_hash.into();
        let handler_profile_hash = handler_profile_hash.into();
        let effect_log_hash = effect_log_hash.into();

        validate_parent_tree_ids(&parent_tree_ids)?;
        validate_blake3_hex("initial_state_hash", &initial_state_hash)?;
        validate_blake3_hex("policy_tree_hash", &policy_tree_hash)?;
        validate_blake3_hex("handler_profile_hash", &handler_profile_hash)?;
        validate_blake3_hex("effect_log_hash", &effect_log_hash)?;

        let recipe_digest = compute_trace_recipe_digest(
            &initial_state_hash,
            &policy_tree_hash,
            &handler_profile_hash,
            &effect_log_hash,
        );
        let tool_closure_digest = compute_tool_closure_digest(&handler_profile_hash);
        let derivation_id = compute_mantle_commit_derivation_id(
            COMMIT_DERIVATION_SCHEMA_V1,
            &parent_tree_ids,
            MOLTEN_TRACE_DERIVATION_MODE,
            &recipe_digest,
            &tool_closure_digest,
        );

        Ok(Self {
            schema_version: COMMIT_DERIVATION_SCHEMA_V1.to_string(),
            parent_tree_ids,
            mode: MOLTEN_TRACE_DERIVATION_MODE.to_string(),
            initial_state_hash,
            policy_tree_hash,
            handler_profile_hash,
            effect_log_hash,
            recipe_digest,
            tool_closure_digest,
            derivation_id,
        })
    }

    /// Construct a `MoltenTraceDerivationV1` from Aspen `blake3:<64-hex>` content references.
    pub fn from_content_refs(
        initial_state_ref: &str,
        policy_tree_ref: &str,
        handler_profile_ref: &str,
        effect_log_ref: &str,
    ) -> Result<Self, TraceDerivationError> {
        let initial_state_hash = strip_content_ref("initial_state_hash", initial_state_ref)?;
        let policy_tree_hash = strip_content_ref("policy_tree_hash", policy_tree_ref)?;
        let handler_profile_hash = strip_content_ref("handler_profile_hash", handler_profile_ref)?;
        let effect_log_hash = strip_content_ref("effect_log_hash", effect_log_ref)?;
        Self::new(
            initial_state_hash,
            policy_tree_hash,
            handler_profile_hash,
            effect_log_hash,
        )
    }

    /// Produce a rebased derivation with `policy_tree_hash` swapped to `new_policy_tree_hash`,
    /// preserving the exact pinned `parent_tree_ids`, `initial_state_hash`, `handler_profile_hash`,
    /// and `effect_log_hash`.
    pub fn rebased_policy(
        &self,
        new_policy_tree_hash: impl Into<String>,
    ) -> Result<Self, TraceDerivationError> {
        self.validate()?;
        Self::with_parent_tree_ids(
            self.parent_tree_ids.clone(),
            self.initial_state_hash.clone(),
            new_policy_tree_hash,
            self.handler_profile_hash.clone(),
            self.effect_log_hash.clone(),
        )
    }

    /// Fail-closed validation verifying schema, parent ordering/uniqueness, every pinned digest,
    /// `recipe_digest`, `tool_closure_digest`, and canonical `derivation_id`.
    pub fn validate(&self) -> Result<(), TraceDerivationError> {
        if self.schema_version != COMMIT_DERIVATION_SCHEMA_V1 {
            return Err(TraceDerivationError::UnsupportedSchemaVersion {
                version: self.schema_version.clone(),
            });
        }
        if self.mode != MOLTEN_TRACE_DERIVATION_MODE {
            return Err(TraceDerivationError::UnsupportedMode {
                mode: self.mode.clone(),
            });
        }
        validate_parent_tree_ids(&self.parent_tree_ids)?;
        validate_blake3_hex("initial_state_hash", &self.initial_state_hash)?;
        validate_blake3_hex("policy_tree_hash", &self.policy_tree_hash)?;
        validate_blake3_hex("handler_profile_hash", &self.handler_profile_hash)?;
        validate_blake3_hex("effect_log_hash", &self.effect_log_hash)?;
        validate_blake3_hex("recipe_digest", &self.recipe_digest)?;
        validate_blake3_hex("tool_closure_digest", &self.tool_closure_digest)?;
        validate_blake3_hex("derivation_id", &self.derivation_id)?;

        let expected_recipe = compute_trace_recipe_digest(
            &self.initial_state_hash,
            &self.policy_tree_hash,
            &self.handler_profile_hash,
            &self.effect_log_hash,
        );
        if self.recipe_digest != expected_recipe {
            return Err(TraceDerivationError::RecipeDigestMismatch {
                expected: self.recipe_digest.clone(),
                actual: expected_recipe,
            });
        }

        let expected_tool_closure = compute_tool_closure_digest(&self.handler_profile_hash);
        if self.tool_closure_digest != expected_tool_closure {
            return Err(TraceDerivationError::ToolClosureDigestMismatch {
                expected: self.tool_closure_digest.clone(),
                actual: expected_tool_closure,
            });
        }

        let expected_derivation_id = compute_mantle_commit_derivation_id(
            &self.schema_version,
            &self.parent_tree_ids,
            &self.mode,
            &self.recipe_digest,
            &self.tool_closure_digest,
        );
        if self.derivation_id != expected_derivation_id {
            return Err(TraceDerivationError::DerivationIdMismatch {
                expected: self.derivation_id.clone(),
                actual: expected_derivation_id,
            });
        }

        Ok(())
    }

    /// Encode this derivation as a canonical Preserves record.
    pub fn to_preserves(&self) -> IoValue {
        record(
            "molten-trace-derivation-v1",
            vec![
                string(&self.schema_version),
                record(
                    "parent-tree-ids",
                    vec![sequence(self.parent_tree_ids.iter().map(string).collect())],
                ),
                record("mode", vec![string(&self.mode)]),
                record("initial-state-hash", vec![string(&self.initial_state_hash)]),
                record("policy-tree-hash", vec![string(&self.policy_tree_hash)]),
                record("handler-profile-hash", vec![string(&self.handler_profile_hash)]),
                record("effect-log-hash", vec![string(&self.effect_log_hash)]),
                record("recipe-digest", vec![string(&self.recipe_digest)]),
                record("tool-closure-digest", vec![string(&self.tool_closure_digest)]),
                record("derivation-id", vec![string(&self.derivation_id)]),
            ],
        )
    }

    /// Decode a Preserves record into [`MoltenTraceDerivationV1`] and validate fail-closed.
    pub fn from_preserves(value: &IoValue) -> Result<Self, TraceDerivationError> {
        let fields = value
            .collect_simple_record("molten-trace-derivation-v1", Some(10))
            .ok_or_else(|| TraceDerivationError::InvalidPreservesEncoding {
                message: "expected <molten-trace-derivation-v1 ...> with 10 fields".to_string(),
            })?;

        require_schema_value(&fields[0], COMMIT_DERIVATION_SCHEMA_V1, "molten trace derivation")
            .map_err(|err| TraceDerivationError::InvalidPreservesEncoding {
                message: err.to_string(),
            })?;

        let parent_tree_ids = decode_parent_tree_ids(&fields[1])?;
        let mode = decode_record_string(&fields[2], "mode")?;
        let initial_state_hash = decode_record_string(&fields[3], "initial-state-hash")?;
        let policy_tree_hash = decode_record_string(&fields[4], "policy-tree-hash")?;
        let handler_profile_hash = decode_record_string(&fields[5], "handler-profile-hash")?;
        let effect_log_hash = decode_record_string(&fields[6], "effect-log-hash")?;
        let recipe_digest = decode_record_string(&fields[7], "recipe-digest")?;
        let tool_closure_digest = decode_record_string(&fields[8], "tool-closure-digest")?;
        let derivation_id = decode_record_string(&fields[9], "derivation-id")?;

        let derivation = Self {
            schema_version: COMMIT_DERIVATION_SCHEMA_V1.to_string(),
            parent_tree_ids,
            mode,
            initial_state_hash,
            policy_tree_hash,
            handler_profile_hash,
            effect_log_hash,
            recipe_digest,
            tool_closure_digest,
            derivation_id,
        };
        derivation.validate()?;
        Ok(derivation)
    }

    /// Render the wire-compatible `mantle.vcs.commit-derivation.v1` JSON object.
    ///
    /// All fields are canonical ASCII identifiers or lowercase 64-hex digests, so no
    /// string escaping is required after validation.
    pub fn to_mantle_wire_json(&self) -> Result<String, TraceDerivationError> {
        self.validate()?;
        let mut json = String::from("{\"schema_version\":\"");
        json.push_str(&self.schema_version);
        json.push_str("\",\"parent_tree_ids\":[");
        for (idx, parent) in self.parent_tree_ids.iter().enumerate() {
            if idx > 0 {
                json.push(',');
            }
            json.push('"');
            json.push_str(parent);
            json.push('"');
        }
        json.push_str("],\"mode\":\"");
        json.push_str(&self.mode);
        json.push_str("\",\"recipe_digest\":\"");
        json.push_str(&self.recipe_digest);
        json.push_str("\",\"tool_closure_digest\":\"");
        json.push_str(&self.tool_closure_digest);
        json.push_str("\"}");
        Ok(json)
    }
}

/// Returns `true` iff `value` is an exact 64-character lowercase hexadecimal BLAKE3 digest.
#[must_use]
pub fn is_canonical_blake3_hex(value: &str) -> bool {
    value.len() == BLAKE3_HEX_LEN
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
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

fn validate_blake3_hex(field: &'static str, value: &str) -> Result<(), TraceDerivationError> {
    if is_canonical_blake3_hex(value) {
        Ok(())
    } else {
        Err(TraceDerivationError::InvalidDigest {
            field,
            value: value.to_string(),
        })
    }
}

fn strip_content_ref(field: &'static str, reference: &str) -> Result<String, TraceDerivationError> {
    ref_digest(reference)
        .map(ToString::to_string)
        .map_err(|_| TraceDerivationError::InvalidDigest {
            field,
            value: reference.to_string(),
        })
}

fn validate_parent_tree_ids(parent_tree_ids: &[String]) -> Result<(), TraceDerivationError> {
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
            return Err(TraceDerivationError::DuplicateParentTreeId {
                digest: parent.clone(),
            });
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

fn decode_record_string(
    value: &preserves::Value<IoValue>,
    label: &'static str,
) -> Result<String, TraceDerivationError> {
    record_string_value(value, label).map_err(|err| TraceDerivationError::InvalidPreservesEncoding {
        message: err.to_string(),
    })
}

fn decode_parent_tree_ids(
    value: &preserves::Value<IoValue>,
) -> Result<Vec<String>, TraceDerivationError> {
    let io = value_to_iovalue(value);
    let fields = io
        .collect_simple_record("parent-tree-ids", Some(1))
        .ok_or_else(|| TraceDerivationError::InvalidPreservesEncoding {
            message: "expected <parent-tree-ids ...>".to_string(),
        })?;
    let items = fields[0]
        .collect_sequence()
        .ok_or_else(|| TraceDerivationError::InvalidPreservesEncoding {
            message: "parent-tree-ids must be a sequence".to_string(),
        })?;
    if items.len() > MAX_TRACE_PARENT_TREES {
        return Err(TraceDerivationError::ParentLimitExceeded {
            count: items.len(),
            max: MAX_TRACE_PARENT_TREES,
        });
    }
    let mut parents = Vec::with_capacity(items.len());
    for item in items.iter() {
        let digest = item
            .as_string()
            .map(|s| s.into_owned())
            .ok_or_else(|| TraceDerivationError::InvalidPreservesEncoding {
                message: "parent-tree-id entry must be a string".to_string(),
            })?;
        parents.push(digest);
    }
    Ok(parents)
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
        let encoded = u64::try_from(count).unwrap_or(u64::MAX);
        self.bytes(label, &encoded.to_le_bytes());
    }

    fn part(&mut self, value: &[u8]) {
        let length = u64::try_from(value.len()).unwrap_or(u64::MAX);
        self.bytes.extend_from_slice(&length.to_le_bytes());
        self.bytes.extend_from_slice(value);
    }

    fn finish_hex(self) -> String {
        ContentRef::of_bytes(&self.bytes).hex().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_of(ch: char) -> String {
        ch.to_string().repeat(BLAKE3_HEX_LEN)
    }

    fn sample_derivation() -> MoltenTraceDerivationV1 {
        MoltenTraceDerivationV1::new(hex_of('1'), hex_of('2'), hex_of('3'), hex_of('4'))
            .expect("valid sample derivation")
    }

    // r[verify derive.aspen.trace_drv]
    #[test]
    fn derivation_encoding_is_deterministic_and_matches_mantle_golden_drv_id() {
        fn ref_part(hasher: &mut blake3::Hasher, value: &[u8]) {
            let len = u64::try_from(value.len()).unwrap_or(u64::MAX);
            hasher.update(&len.to_le_bytes());
            hasher.update(value);
        }
        fn ref_field(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
            ref_part(hasher, label.as_bytes());
            ref_part(hasher, value);
        }

        let drv_a = sample_derivation();
        let drv_b = sample_derivation();
        assert_eq!(drv_a, drv_b);
        assert!(drv_a.validate().is_ok());
        assert_eq!(drv_a.schema_version, COMMIT_DERIVATION_SCHEMA_V1);
        assert_eq!(drv_a.mode, "hermetic_recipe");
        assert_eq!(drv_a.parent_tree_ids, vec![hex_of('1')]);

        // Independent golden verification against mantle.vcs.commit-derivation.v1 framing.
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"mantle.vcs.commit-derivation.v1");
        ref_field(&mut hasher, "schema_version", b"mantle.vcs.commit-derivation.v1");
        ref_field(&mut hasher, "parent_tree_id_count", &1u64.to_le_bytes());
        ref_field(&mut hasher, "parent_tree_id", drv_a.initial_state_hash.as_bytes());
        ref_field(&mut hasher, "mode", b"hermetic_recipe");
        ref_field(&mut hasher, "recipe_digest", drv_a.recipe_digest.as_bytes());
        ref_field(&mut hasher, "tool_closure_digest", drv_a.tool_closure_digest.as_bytes());
        ref_field(&mut hasher, "has_fod_provenance", &[0]);
        let expected_id = hasher.finalize().to_hex().to_string();
        assert_eq!(drv_a.derivation_id, expected_id);

        let wire_json = drv_a.to_mantle_wire_json().expect("wire json");
        assert!(wire_json.contains("\"schema_version\":\"mantle.vcs.commit-derivation.v1\""));
        assert!(wire_json.contains("\"mode\":\"hermetic_recipe\""));
        assert!(wire_json.contains(&drv_a.recipe_digest));
        assert!(wire_json.contains(&drv_a.tool_closure_digest));
    }

    // r[verify derive.aspen.trace_drv]
    #[test]
    fn policy_rebase_changes_derivation_id_while_pinning_state_and_effect_log() {
        let drv_v1 = sample_derivation();
        let drv_v2 = drv_v1.rebased_policy(hex_of('9')).expect("rebased policy");

        assert_eq!(drv_v1.initial_state_hash, drv_v2.initial_state_hash);
        assert_eq!(drv_v1.handler_profile_hash, drv_v2.handler_profile_hash);
        assert_eq!(drv_v1.effect_log_hash, drv_v2.effect_log_hash);
        assert_eq!(drv_v1.tool_closure_digest, drv_v2.tool_closure_digest);
        assert_ne!(drv_v1.policy_tree_hash, drv_v2.policy_tree_hash);
        assert_ne!(drv_v1.recipe_digest, drv_v2.recipe_digest);
        assert_ne!(drv_v1.derivation_id, drv_v2.derivation_id);
        assert!(drv_v2.validate().is_ok());
    }

    // r[verify derive.aspen.trace_drv]
    #[test]
    fn preserves_round_trip_and_content_ref_constructor_succeed() {
        let drv = MoltenTraceDerivationV1::from_content_refs(
            &format!("blake3:{}", hex_of('a')),
            &format!("blake3:{}", hex_of('b')),
            &format!("blake3:{}", hex_of('c')),
            &format!("blake3:{}", hex_of('d')),
        )
        .expect("from_content_refs");

        let encoded = drv.to_preserves();
        let decoded = MoltenTraceDerivationV1::from_preserves(&encoded).expect("decode preserves");
        assert_eq!(drv, decoded);
    }

    // r[verify derive.aspen.trace_drv]
    #[test]
    fn tamper_rejection_fails_closed_on_any_mutated_field() {
        let base = sample_derivation();

        let mut bad_drv_id = base.clone();
        bad_drv_id.derivation_id = hex_of('f');
        assert!(matches!(
            bad_drv_id.validate(),
            Err(TraceDerivationError::DerivationIdMismatch { .. })
        ));

        let mut bad_policy = base.clone();
        bad_policy.policy_tree_hash = hex_of('e');
        assert!(matches!(
            bad_policy.validate(),
            Err(TraceDerivationError::RecipeDigestMismatch { .. })
        ));

        let mut bad_effect = base.clone();
        bad_effect.effect_log_hash = hex_of('d');
        assert!(matches!(
            bad_effect.validate(),
            Err(TraceDerivationError::RecipeDigestMismatch { .. })
        ));

        let mut bad_handler = base.clone();
        bad_handler.handler_profile_hash = hex_of('c');
        assert!(matches!(
            bad_handler.validate(),
            Err(TraceDerivationError::RecipeDigestMismatch { .. })
        ));

        let mut bad_tool_closure = base.clone();
        bad_tool_closure.tool_closure_digest = hex_of('b');
        assert!(matches!(
            bad_tool_closure.validate(),
            Err(TraceDerivationError::ToolClosureDigestMismatch { .. })
        ));

        let mut bad_schema = base.clone();
        bad_schema.schema_version = "mantle.vcs.commit-derivation.v2".to_string();
        assert!(matches!(
            bad_schema.validate(),
            Err(TraceDerivationError::UnsupportedSchemaVersion { .. })
        ));

        // Uppercase hex rejected fail-closed.
        let upper_err = MoltenTraceDerivationV1::new(hex_of('A'), hex_of('2'), hex_of('3'), hex_of('4'));
        assert!(matches!(
            upper_err,
            Err(TraceDerivationError::InvalidDigest { .. })
        ));

        // Unsorted and duplicate parent_tree_ids rejected fail-closed.
        let unsorted = MoltenTraceDerivationV1::with_parent_tree_ids(
            vec![hex_of('b'), hex_of('a')],
            hex_of('1'),
            hex_of('2'),
            hex_of('3'),
            hex_of('4'),
        );
        assert_eq!(unsorted, Err(TraceDerivationError::UnsortedParentTreeIds));

        let duplicate = MoltenTraceDerivationV1::with_parent_tree_ids(
            vec![hex_of('a'), hex_of('a')],
            hex_of('1'),
            hex_of('2'),
            hex_of('3'),
            hex_of('4'),
        );
        assert!(matches!(
            duplicate,
            Err(TraceDerivationError::DuplicateParentTreeId { .. })
        ));
    }
}
