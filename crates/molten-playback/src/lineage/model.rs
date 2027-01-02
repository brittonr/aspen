/// Aspen `blake3:<64-hex>` content references for constructing a [`TraceDerivationV1`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TraceContentRefs<'a> {
    pub initial_state_ref: &'a str,
    pub policy_tree_ref: &'a str,
    pub handler_profile_ref: &'a str,
    pub effect_log_ref: &'a str,
}

/// Wire-compatible `mantle.vcs.commit-derivation.v1` record for a Molten vat/dataspace replay log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceDerivationV1 {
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

impl TraceDerivationV1 {
    /// Construct and seal a linear `TraceDerivationV1` whose single parent tree is
    /// `initial_state_hash`.
    pub fn new(
        initial_state_hash: impl Into<String>,
        policy_tree_hash: impl Into<String>,
        handler_profile_hash: impl Into<String>,
        effect_log_hash: impl Into<String>,
    ) -> Result<Self, super::fault::TraceDerivationError> {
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

    /// Construct and seal a `TraceDerivationV1` with explicit sorted parent tree digests
    /// (0 = root, 1 = linear, >=2 = merge).
    pub fn with_parent_tree_ids(
        parent_tree_ids: Vec<String>,
        initial_state_hash: impl Into<String>,
        policy_tree_hash: impl Into<String>,
        handler_profile_hash: impl Into<String>,
        effect_log_hash: impl Into<String>,
    ) -> Result<Self, super::fault::TraceDerivationError> {
        let initial_state_hash = initial_state_hash.into();
        let policy_tree_hash = policy_tree_hash.into();
        let handler_profile_hash = handler_profile_hash.into();
        let effect_log_hash = effect_log_hash.into();

        super::hash::validate_parent_tree_ids(&parent_tree_ids)?;
        super::hash::validate_blake3_hex(
            molten_preserves_shell::FieldLabel("initial_state_hash"),
            &initial_state_hash,
        )?;
        super::hash::validate_blake3_hex(molten_preserves_shell::FieldLabel("policy_tree_hash"), &policy_tree_hash)?;
        super::hash::validate_blake3_hex(
            molten_preserves_shell::FieldLabel("handler_profile_hash"),
            &handler_profile_hash,
        )?;
        super::hash::validate_blake3_hex(molten_preserves_shell::FieldLabel("effect_log_hash"), &effect_log_hash)?;

        let recipe_digest = super::hash::compute_trace_recipe_digest(&super::hash::TraceRecipeInput {
            initial_state_hash: &initial_state_hash,
            policy_tree_hash: &policy_tree_hash,
            handler_profile_hash: &handler_profile_hash,
            effect_log_hash: &effect_log_hash,
        });
        let tool_closure_digest = super::hash::compute_tool_closure_digest(&handler_profile_hash);
        let derivation_id =
            super::hash::compute_mantle_commit_derivation_id(&super::hash::MantleCommitDerivationInput {
                schema_version: super::COMMIT_DERIVATION_SCHEMA_V1,
                parent_tree_ids: &parent_tree_ids,
                mode: super::MOLTEN_TRACE_DERIVATION_MODE,
                recipe_digest: &recipe_digest,
                tool_closure_digest: &tool_closure_digest,
            });

        debug_assert!(super::hash::is_canonical_blake3_hex(&recipe_digest));
        debug_assert!(super::hash::is_canonical_blake3_hex(&derivation_id));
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

    /// Construct a `TraceDerivationV1` from Aspen `blake3:<64-hex>` content references.
    pub fn from_content_refs(refs: &TraceContentRefs<'_>) -> Result<Self, super::fault::TraceDerivationError> {
        let initial_state_hash = super::hash::strip_content_ref(
            molten_preserves_shell::FieldLabel("initial_state_hash"),
            refs.initial_state_ref,
        )?;
        let policy_tree_hash = super::hash::strip_content_ref(
            molten_preserves_shell::FieldLabel("policy_tree_hash"),
            refs.policy_tree_ref,
        )?;
        let handler_profile_hash = super::hash::strip_content_ref(
            molten_preserves_shell::FieldLabel("handler_profile_hash"),
            refs.handler_profile_ref,
        )?;
        let effect_log_hash =
            super::hash::strip_content_ref(molten_preserves_shell::FieldLabel("effect_log_hash"), refs.effect_log_ref)?;
        Self::new(initial_state_hash, policy_tree_hash, handler_profile_hash, effect_log_hash)
    }

    /// Produce a rebased derivation with `policy_tree_hash` swapped to `new_policy_tree_hash`,
    /// preserving the exact pinned `parent_tree_ids`, `initial_state_hash`, `handler_profile_hash`,
    /// and `effect_log_hash`.
    pub fn rebased_policy(
        &self,
        new_policy_tree_hash: impl Into<String>,
    ) -> Result<Self, super::fault::TraceDerivationError> {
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
    pub fn validate(&self) -> Result<(), super::fault::TraceDerivationError> {
        if self.schema_version != super::COMMIT_DERIVATION_SCHEMA_V1 {
            return Err(super::fault::TraceDerivationError::UnsupportedSchemaVersion {
                version: self.schema_version.clone(),
            });
        }
        if self.mode != super::MOLTEN_TRACE_DERIVATION_MODE {
            return Err(super::fault::TraceDerivationError::UnsupportedMode {
                mode: self.mode.clone(),
            });
        }
        super::hash::validate_parent_tree_ids(&self.parent_tree_ids)?;
        super::hash::validate_blake3_hex(
            molten_preserves_shell::FieldLabel("initial_state_hash"),
            &self.initial_state_hash,
        )?;
        super::hash::validate_blake3_hex(
            molten_preserves_shell::FieldLabel("policy_tree_hash"),
            &self.policy_tree_hash,
        )?;
        super::hash::validate_blake3_hex(
            molten_preserves_shell::FieldLabel("handler_profile_hash"),
            &self.handler_profile_hash,
        )?;
        super::hash::validate_blake3_hex(molten_preserves_shell::FieldLabel("effect_log_hash"), &self.effect_log_hash)?;
        super::hash::validate_blake3_hex(molten_preserves_shell::FieldLabel("recipe_digest"), &self.recipe_digest)?;
        super::hash::validate_blake3_hex(
            molten_preserves_shell::FieldLabel("tool_closure_digest"),
            &self.tool_closure_digest,
        )?;
        super::hash::validate_blake3_hex(molten_preserves_shell::FieldLabel("derivation_id"), &self.derivation_id)?;

        let expected_recipe = super::hash::compute_trace_recipe_digest(&super::hash::TraceRecipeInput {
            initial_state_hash: &self.initial_state_hash,
            policy_tree_hash: &self.policy_tree_hash,
            handler_profile_hash: &self.handler_profile_hash,
            effect_log_hash: &self.effect_log_hash,
        });
        if self.recipe_digest != expected_recipe {
            return Err(super::fault::TraceDerivationError::RecipeDigestMismatch {
                expected: self.recipe_digest.clone(),
                actual: expected_recipe,
            });
        }

        let expected_tool_closure = super::hash::compute_tool_closure_digest(&self.handler_profile_hash);
        if self.tool_closure_digest != expected_tool_closure {
            return Err(super::fault::TraceDerivationError::ToolClosureDigestMismatch {
                expected: self.tool_closure_digest.clone(),
                actual: expected_tool_closure,
            });
        }

        let expected_derivation_id =
            super::hash::compute_mantle_commit_derivation_id(&super::hash::MantleCommitDerivationInput {
                schema_version: &self.schema_version,
                parent_tree_ids: &self.parent_tree_ids,
                mode: &self.mode,
                recipe_digest: &self.recipe_digest,
                tool_closure_digest: &self.tool_closure_digest,
            });
        if self.derivation_id != expected_derivation_id {
            return Err(super::fault::TraceDerivationError::DerivationIdMismatch {
                expected: self.derivation_id.clone(),
                actual: expected_derivation_id,
            });
        }

        debug_assert_eq!(self.recipe_digest, expected_recipe);
        debug_assert_eq!(self.derivation_id, expected_derivation_id);
        Ok(())
    }
}
