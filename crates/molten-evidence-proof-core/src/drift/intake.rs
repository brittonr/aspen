//! Summary normalization: one field per path, declared variances only for compared fields.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NormalizedInput {
    pub(super) workflow: String,
    pub(super) left_fields: alloc::collections::BTreeMap<String, ReceiptField>,
    pub(super) right_fields: alloc::collections::BTreeMap<String, ReceiptField>,
    pub(super) variances: alloc::collections::BTreeMap<String, String>,
}

pub(super) fn normalize_input(input: &ComparisonInput) -> Result<NormalizedInput> {
    crate::refs::require_non_empty(
        &input.left.workflow,
        molten_preserves_core::view::FieldLabel("drift left workflow"),
    )?;
    crate::refs::require_non_empty(
        &input.right.workflow,
        molten_preserves_core::view::FieldLabel("drift right workflow"),
    )?;
    if input.left.workflow != input.right.workflow {
        return Err(KernelError::invalid(format!(
            "drift summaries compare different workflows: {} vs {}",
            input.left.workflow, input.right.workflow
        )));
    }
    let left_fields = field_map("left", &input.left.fields)?;
    let right_fields = field_map("right", &input.right.fields)?;
    let variances = variance_map(&input.allowed_variances, &left_fields, &right_fields)?;
    debug_assert_eq!(input.left.workflow, input.right.workflow);
    debug_assert!(!left_fields.is_empty());
    Ok(NormalizedInput {
        workflow: input.left.workflow.clone(),
        left_fields,
        right_fields,
        variances,
    })
}

fn field_map(label: &str, fields: &[ReceiptField]) -> Result<alloc::collections::BTreeMap<String, ReceiptField>> {
    if fields.is_empty() {
        return Err(KernelError::invalid(format!("{label} drift summary requires fields")));
    }
    if fields.len() > MAX_DRIFT_FIELDS {
        return Err(KernelError::invalid(format!(
            "{label} drift summary field count {} exceeds bound {MAX_DRIFT_FIELDS}",
            fields.len()
        )));
    }
    let mut map = alloc::collections::BTreeMap::new();
    for field in fields {
        validate_field(field)?;
        if map.insert(field.path.clone(), field.clone()).is_some() {
            return Err(KernelError::invalid(format!("duplicate {label} drift field path {}", field.path)));
        }
    }
    Ok(map)
}

fn variance_map(
    variances: &[AllowedVariance],
    left_fields: &alloc::collections::BTreeMap<String, ReceiptField>,
    right_fields: &alloc::collections::BTreeMap<String, ReceiptField>,
) -> Result<alloc::collections::BTreeMap<String, String>> {
    if variances.len() > MAX_DRIFT_VARIANCES {
        return Err(KernelError::invalid(format!(
            "drift variance count {} exceeds bound {MAX_DRIFT_VARIANCES}",
            variances.len()
        )));
    }
    let mut map = alloc::collections::BTreeMap::new();
    for variance in variances {
        crate::refs::require_non_empty(&variance.path, molten_preserves_core::view::FieldLabel("drift variance path"))?;
        validate_variance_reason(&variance.reason)?;
        if !left_fields.contains_key(&variance.path) && !right_fields.contains_key(&variance.path) {
            return Err(KernelError::invalid(format!(
                "variance path {} does not name a compared field",
                variance.path
            )));
        }
        if map.insert(variance.path.clone(), variance.reason.clone()).is_some() {
            return Err(KernelError::invalid(format!("duplicate drift variance path {}", variance.path)));
        }
    }
    debug_assert_eq!(map.len(), variances.len());
    debug_assert!(map.len() <= MAX_DRIFT_VARIANCES);
    Ok(map)
}

pub(super) fn validate_field(field: &ReceiptField) -> Result<()> {
    crate::refs::require_non_empty(&field.path, molten_preserves_core::view::FieldLabel("drift field path"))?;
    crate::refs::require_non_empty(&field.value, molten_preserves_core::view::FieldLabel("drift field value"))?;
    if field.is_ref {
        crate::refs::validate_content_ref(&field.value).map_err(|error| {
            KernelError::invalid(format!("invalid drift field ref {}: {}", field.path, error.nested()))
        })?;
    }
    Ok(())
}

fn validate_variance_reason(reason: &str) -> Result<()> {
    match reason {
        "runtime-path" | "diagnostic-log" | "store-path" | "temporary-root" | "rendered-output" => Ok(()),
        other => Err(KernelError::invalid(format!("unsupported drift variance reason {other}"))),
    }
}
