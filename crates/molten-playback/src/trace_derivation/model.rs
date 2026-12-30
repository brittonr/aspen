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
    ) -> Result<Self, super::error::TraceDerivationError> {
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
    ) -> Result<Self, super::error::TraceDerivationError> {
        let initial_state_hash = initial_state_hash.into();
        let policy_tree_hash = policy_tree_hash.into();
        let handler_profile_hash = handler_profile_hash.into();
        let effect_log_hash = effect_log_hash.into();

        super::digest::validate_parent_tree_ids(&parent_tree_ids)?;
        super::digest::validate_blake3_hex("initial_state_hash", &initial_state_hash)?;
        super::digest::validate_blake3_hex("policy_tree_hash", &policy_tree_hash)?;
        super::digest::validate_blake3_hex("handler_profile_hash", &handler_profile_hash)?;
        super::digest::validate_blake3_hex("effect_log_hash", &effect_log_hash)?;

        let recipe_digest = super::digest::compute_trace_recipe_digest(
            &initial_state_hash,
            &policy_tree_hash,
            &handler_profile_hash,
            &effect_log_hash,
        );
        let tool_closure_digest = super::digest::compute_tool_closure_digest(&handler_profile_hash);
        let derivation_id = super::digest::compute_mantle_commit_derivation_id(
            super::COMMIT_DERIVATION_SCHEMA_V1,
            &parent_tree_ids,
            super::MOLTEN_TRACE_DERIVATION_MODE,
            &recipe_digest,
            &tool_closure_digest,
        );

        Ok(Self {
            schema_version: super::COMMIT_DERIVATION_SCHEMA_V1.to_string(),
            parent_tree_ids,
            mode: super::MOLTEN_TRACE_DERIVATION_MODE.to_string(),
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
    ) -> Result<Self, super::error::TraceDerivationError> {
        let initial_state_hash = super::digest::strip_content_ref("initial_state_hash", initial_state_ref)?;
        let policy_tree_hash = super::digest::strip_content_ref("policy_tree_hash", policy_tree_ref)?;
        let handler_profile_hash = super::digest::strip_content_ref("handler_profile_hash", handler_profile_ref)?;
        let effect_log_hash = super::digest::strip_content_ref("effect_log_hash", effect_log_ref)?;
        Self::new(initial_state_hash, policy_tree_hash, handler_profile_hash, effect_log_hash)
    }

    /// Produce a rebased derivation with `policy_tree_hash` swapped to `new_policy_tree_hash`,
    /// preserving the exact pinned `parent_tree_ids`, `initial_state_hash`, `handler_profile_hash`,
    /// and `effect_log_hash`.
    pub fn rebased_policy(
        &self,
        new_policy_tree_hash: impl Into<String>,
    ) -> Result<Self, super::error::TraceDerivationError> {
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
    pub fn validate(&self) -> Result<(), super::error::TraceDerivationError> {
        if self.schema_version != super::COMMIT_DERIVATION_SCHEMA_V1 {
            return Err(super::error::TraceDerivationError::UnsupportedSchemaVersion {
                version: self.schema_version.clone(),
            });
        }
        if self.mode != super::MOLTEN_TRACE_DERIVATION_MODE {
            return Err(super::error::TraceDerivationError::UnsupportedMode {
                mode: self.mode.clone(),
            });
        }
        super::digest::validate_parent_tree_ids(&self.parent_tree_ids)?;
        super::digest::validate_blake3_hex("initial_state_hash", &self.initial_state_hash)?;
        super::digest::validate_blake3_hex("policy_tree_hash", &self.policy_tree_hash)?;
        super::digest::validate_blake3_hex("handler_profile_hash", &self.handler_profile_hash)?;
        super::digest::validate_blake3_hex("effect_log_hash", &self.effect_log_hash)?;
        super::digest::validate_blake3_hex("recipe_digest", &self.recipe_digest)?;
        super::digest::validate_blake3_hex("tool_closure_digest", &self.tool_closure_digest)?;
        super::digest::validate_blake3_hex("derivation_id", &self.derivation_id)?;

        let expected_recipe = super::digest::compute_trace_recipe_digest(
            &self.initial_state_hash,
            &self.policy_tree_hash,
            &self.handler_profile_hash,
            &self.effect_log_hash,
        );
        if self.recipe_digest != expected_recipe {
            return Err(super::error::TraceDerivationError::RecipeDigestMismatch {
                expected: self.recipe_digest.clone(),
                actual: expected_recipe,
            });
        }

        let expected_tool_closure = super::digest::compute_tool_closure_digest(&self.handler_profile_hash);
        if self.tool_closure_digest != expected_tool_closure {
            return Err(super::error::TraceDerivationError::ToolClosureDigestMismatch {
                expected: self.tool_closure_digest.clone(),
                actual: expected_tool_closure,
            });
        }

        let expected_derivation_id = super::digest::compute_mantle_commit_derivation_id(
            &self.schema_version,
            &self.parent_tree_ids,
            &self.mode,
            &self.recipe_digest,
            &self.tool_closure_digest,
        );
        if self.derivation_id != expected_derivation_id {
            return Err(super::error::TraceDerivationError::DerivationIdMismatch {
                expected: self.derivation_id.clone(),
                actual: expected_derivation_id,
            });
        }

        Ok(())
    }
}
