use super::COMMIT_DERIVATION_SCHEMA_V1;
use super::MOLTEN_TRACE_DERIVATION_MODE;
use super::digest::compute_mantle_commit_derivation_id;
use super::digest::compute_tool_closure_digest;
use super::digest::compute_trace_recipe_digest;
use super::digest::strip_content_ref;
use super::digest::validate_blake3_hex;
use super::digest::validate_parent_tree_ids;
use super::error::TraceDerivationError;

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
        Self::new(initial_state_hash, policy_tree_hash, handler_profile_hash, effect_log_hash)
    }

    /// Produce a rebased derivation with `policy_tree_hash` swapped to `new_policy_tree_hash`,
    /// preserving the exact pinned `parent_tree_ids`, `initial_state_hash`, `handler_profile_hash`,
    /// and `effect_log_hash`.
    pub fn rebased_policy(&self, new_policy_tree_hash: impl Into<String>) -> Result<Self, TraceDerivationError> {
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
}
