//! Summary normalization: one field per path, declared variances only for compared fields.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NormalizedInput {
    pub(super) workflow: String,
    pub(super) left_fields: alloc::collections::BTreeMap<String, EvidenceField>,
    pub(super) right_fields: alloc::collections::BTreeMap<String, EvidenceField>,
    pub(super) variances: alloc::collections::BTreeMap<String, String>,
}

pub(super) fn normalize_input(input: &ComparisonInput) -> Result<NormalizedInput> {
    validate_text("left workflow", &input.left.workflow)?;
    validate_text("right workflow", &input.right.workflow)?;
    if input.left.workflow != input.right.workflow {
        return Err(EvidenceError::invalid(format!(
            "drift summaries compare different workflows: {} vs {}",
            input.left.workflow, input.right.workflow
        )));
    }
    let left_fields = field_map("left", &input.left.fields)?;
    let right_fields = field_map("right", &input.right.fields)?;
    let variances = variance_map(&input.allowed_variances, &left_fields, &right_fields)?;
    Ok(NormalizedInput {
        workflow: input.left.workflow.clone(),
        left_fields,
        right_fields,
        variances,
    })
}

fn field_map(label: &str, fields: &[EvidenceField]) -> Result<alloc::collections::BTreeMap<String, EvidenceField>> {
    if fields.is_empty() {
        return Err(EvidenceError::invalid(format!("{label} drift summary requires fields")));
    }
    if fields.len() > MAX_DRIFT_FIELDS {
        return Err(EvidenceError::invalid(format!(
            "{label} drift summary field count {} exceeds bound {MAX_DRIFT_FIELDS}",
            fields.len()
        )));
    }
    let mut map = alloc::collections::BTreeMap::new();
    for field in fields {
        validate_field(field)?;
        if map.insert(field.path.clone(), field.clone()).is_some() {
            return Err(EvidenceError::invalid(format!("duplicate {label} drift field path {}", field.path)));
        }
    }
    Ok(map)
}

fn variance_map(
    variances: &[AllowedVariance],
    left_fields: &alloc::collections::BTreeMap<String, EvidenceField>,
    right_fields: &alloc::collections::BTreeMap<String, EvidenceField>,
) -> Result<alloc::collections::BTreeMap<String, String>> {
    if variances.len() > MAX_DRIFT_VARIANCES {
        return Err(EvidenceError::invalid(format!(
            "drift variance count {} exceeds bound {MAX_DRIFT_VARIANCES}",
            variances.len()
        )));
    }
    let mut map = alloc::collections::BTreeMap::new();
    for variance in variances {
        validate_text("variance path", &variance.path)?;
        validate_variance_reason(&variance.reason)?;
        if !left_fields.contains_key(&variance.path) && !right_fields.contains_key(&variance.path) {
            return Err(EvidenceError::invalid(format!(
                "variance path {} does not name a compared field",
                variance.path
            )));
        }
        if map.insert(variance.path.clone(), variance.reason.clone()).is_some() {
            return Err(EvidenceError::invalid(format!("duplicate drift variance path {}", variance.path)));
        }
    }
    Ok(map)
}

pub(super) fn validate_field(field: &EvidenceField) -> Result<()> {
    validate_text("field path", &field.path)?;
    validate_text("field value", &field.value)?;
    if field.is_ref {
        crate::refs::validate_content_ref(&field.value).map_err(|error| {
            EvidenceError::invalid(format!("invalid drift field ref {}: {}", field.path, error.nested()))
        })?;
    }
    Ok(())
}

fn validate_variance_reason(reason: &str) -> Result<()> {
    match reason {
        "runtime-path" | "diagnostic-log" | "store-path" | "temporary-root" | "rendered-output" => Ok(()),
        other => Err(EvidenceError::invalid(format!("unsupported drift variance reason {other}"))),
    }
}

pub(super) fn validate_text(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(EvidenceError::invalid(format!("drift {label} must not be empty")))
    } else {
        Ok(())
    }
}
