impl super::model::TraceDerivationV1 {
    /// Encode this derivation as a canonical Preserves record.
    pub fn to_preserves(&self) -> super::super::IoValue {
        super::super::record("molten-trace-derivation-v1", vec![
            super::super::string(&self.schema_version),
            super::super::record("parent-tree-ids", vec![super::super::sequence(
                self.parent_tree_ids.iter().map(super::super::string).collect(),
            )]),
            super::super::record("mode", vec![super::super::string(&self.mode)]),
            super::super::record("initial-state-hash", vec![super::super::string(&self.initial_state_hash)]),
            super::super::record("policy-tree-hash", vec![super::super::string(&self.policy_tree_hash)]),
            super::super::record("handler-profile-hash", vec![super::super::string(&self.handler_profile_hash)]),
            super::super::record("effect-log-hash", vec![super::super::string(&self.effect_log_hash)]),
            super::super::record("recipe-digest", vec![super::super::string(&self.recipe_digest)]),
            super::super::record("tool-closure-digest", vec![super::super::string(&self.tool_closure_digest)]),
            super::super::record("derivation-id", vec![super::super::string(&self.derivation_id)]),
        ])
    }

    /// Decode a Preserves record into [`TraceDerivationV1`] and validate fail-closed.
    pub fn from_preserves(value: &super::super::IoValue) -> Result<Self, super::fault::TraceDerivationError> {
        let fields = value.collect_simple_record("molten-trace-derivation-v1", Some(10)).ok_or_else(|| {
            super::fault::TraceDerivationError::InvalidPreservesEncoding {
                message: "expected <molten-trace-derivation-v1 ...> with 10 fields".to_string(),
            }
        })?;

        super::super::require_schema_value(
            &fields[0],
            super::COMMIT_DERIVATION_SCHEMA_V1,
            molten_preserves_shell::FieldLabel("molten trace derivation"),
        )
        .map_err(|err| super::fault::TraceDerivationError::InvalidPreservesEncoding {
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
            schema_version: super::COMMIT_DERIVATION_SCHEMA_V1.to_string(),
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
        debug_assert_eq!(fields.fields_iter().count(), 10);
        debug_assert_eq!(derivation.schema_version, super::COMMIT_DERIVATION_SCHEMA_V1);
        Ok(derivation)
    }

    /// Render the wire-compatible `mantle.vcs.commit-derivation.v1` JSON object.
    ///
    /// All fields are canonical ASCII identifiers or lowercase 64-hex digests, so no
    /// string escaping is required after validation.
    pub fn to_mantle_wire_json(&self) -> Result<String, super::fault::TraceDerivationError> {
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
        debug_assert!(json.starts_with('{'));
        debug_assert!(json.ends_with('}'));
        Ok(json)
    }
}

fn decode_record_string(
    value: &preserves::Value<super::super::IoValue>,
    label: &'static str,
) -> Result<String, super::fault::TraceDerivationError> {
    super::super::record_string_value(value, label).map_err(|err| {
        super::fault::TraceDerivationError::InvalidPreservesEncoding {
            message: err.to_string(),
        }
    })
}

fn decode_parent_tree_ids(
    value: &preserves::Value<super::super::IoValue>,
) -> Result<Vec<String>, super::fault::TraceDerivationError> {
    let io = super::super::value_to_iovalue(value);
    let fields = io.collect_simple_record("parent-tree-ids", Some(1)).ok_or_else(|| {
        super::fault::TraceDerivationError::InvalidPreservesEncoding {
            message: "expected <parent-tree-ids ...>".to_string(),
        }
    })?;
    let items =
        fields[0]
            .collect_sequence()
            .ok_or_else(|| super::fault::TraceDerivationError::InvalidPreservesEncoding {
                message: "parent-tree-ids must be a sequence".to_string(),
            })?;
    if items.len() > super::MAX_TRACE_PARENT_TREES {
        return Err(super::fault::TraceDerivationError::ParentLimitExceeded {
            count: items.len(),
            max: super::MAX_TRACE_PARENT_TREES,
        });
    }
    let mut parents = Vec::with_capacity(items.len());
    for item in items.iter() {
        parents.push(decode_parent_tree_id(item)?);
    }
    debug_assert_eq!(parents.len(), items.len());
    debug_assert!(parents.len() <= super::MAX_TRACE_PARENT_TREES);
    Ok(parents)
}

fn decode_parent_tree_id(
    item: &preserves::Value<super::super::IoValue>,
) -> Result<String, super::fault::TraceDerivationError> {
    item.as_string().map(|s| s.into_owned()).ok_or_else(|| {
        super::fault::TraceDerivationError::InvalidPreservesEncoding {
            message: "parent-tree-id entry must be a string".to_string(),
        }
    })
}
