use super::super::IoValue;
use super::super::record;
use super::super::record_string_value;
use super::super::require_schema_value;
use super::super::sequence;
use super::super::string;
use super::super::value_to_iovalue;
use super::COMMIT_DERIVATION_SCHEMA_V1;
use super::MAX_TRACE_PARENT_TREES;
use super::error::TraceDerivationError;
use super::model::MoltenTraceDerivationV1;

impl MoltenTraceDerivationV1 {
    /// Encode this derivation as a canonical Preserves record.
    pub fn to_preserves(&self) -> IoValue {
        record("molten-trace-derivation-v1", vec![
            string(&self.schema_version),
            record("parent-tree-ids", vec![sequence(self.parent_tree_ids.iter().map(string).collect())]),
            record("mode", vec![string(&self.mode)]),
            record("initial-state-hash", vec![string(&self.initial_state_hash)]),
            record("policy-tree-hash", vec![string(&self.policy_tree_hash)]),
            record("handler-profile-hash", vec![string(&self.handler_profile_hash)]),
            record("effect-log-hash", vec![string(&self.effect_log_hash)]),
            record("recipe-digest", vec![string(&self.recipe_digest)]),
            record("tool-closure-digest", vec![string(&self.tool_closure_digest)]),
            record("derivation-id", vec![string(&self.derivation_id)]),
        ])
    }

    /// Decode a Preserves record into [`MoltenTraceDerivationV1`] and validate fail-closed.
    pub fn from_preserves(value: &IoValue) -> Result<Self, TraceDerivationError> {
        let fields = value.collect_simple_record("molten-trace-derivation-v1", Some(10)).ok_or_else(|| {
            TraceDerivationError::InvalidPreservesEncoding {
                message: "expected <molten-trace-derivation-v1 ...> with 10 fields".to_string(),
            }
        })?;

        require_schema_value(&fields[0], COMMIT_DERIVATION_SCHEMA_V1, "molten trace derivation").map_err(|err| {
            TraceDerivationError::InvalidPreservesEncoding {
                message: err.to_string(),
            }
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

fn decode_record_string(
    value: &preserves::Value<IoValue>,
    label: &'static str,
) -> Result<String, TraceDerivationError> {
    record_string_value(value, label).map_err(|err| TraceDerivationError::InvalidPreservesEncoding {
        message: err.to_string(),
    })
}

fn decode_parent_tree_ids(value: &preserves::Value<IoValue>) -> Result<Vec<String>, TraceDerivationError> {
    let io = value_to_iovalue(value);
    let fields = io.collect_simple_record("parent-tree-ids", Some(1)).ok_or_else(|| {
        TraceDerivationError::InvalidPreservesEncoding {
            message: "expected <parent-tree-ids ...>".to_string(),
        }
    })?;
    let items = fields[0].collect_sequence().ok_or_else(|| TraceDerivationError::InvalidPreservesEncoding {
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
        let digest =
            item.as_string()
                .map(|s| s.into_owned())
                .ok_or_else(|| TraceDerivationError::InvalidPreservesEncoding {
                    message: "parent-tree-id entry must be a string".to_string(),
                })?;
        parents.push(digest);
    }
    Ok(parents)
}
