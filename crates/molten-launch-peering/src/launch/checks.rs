use super::*;

pub(super) fn is_pass(decision: &str) -> bool {
    decision == "pass"
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    molten_preserves_shell::require_allowed_value(
        decision,
        &["pass", "deny", "degraded", "unavailable", "skipped"],
        molten_preserves_shell::FieldLabel("production readiness decision"),
    )
}

pub(super) fn validate_source_gate_status(status: &str) -> Result<()> {
    molten_preserves_shell::require_allowed_value(
        status,
        &[
            SOURCE_REMEDIATED_ZERO_STATUS,
            CONFIGURATION_CLEAN_CAVEAT_STATUS,
            "stale",
            "missing",
            "failed",
        ],
        molten_preserves_shell::FieldLabel("production source gate status"),
    )
}

#[derive(Clone, Copy)]
pub(super) struct Label<'a>(pub(super) &'a str);

#[derive(Clone, Copy)]
pub(super) struct Decision<'a>(pub(super) &'a str);

#[derive(Clone, Copy)]
pub(super) struct MetricBound {
    pub(super) actual: u64,
    pub(super) maximum: u64,
}

pub(super) fn validate_allowed_text(label: Label<'_>, value: &str, allowed: &[&str]) -> Result<()> {
    validate_text_field(label, value)?;
    let field = format!("production {}", label.0);
    molten_preserves_shell::validate_vocabulary(value, allowed, molten_preserves_shell::FieldLabel(&field)).map_err(
        |_| {
            Failure::invalid_harness(format!(
                "unsupported production {} {value}; expected one of {}",
                label.0,
                allowed.join(", ")
            ))
        },
    )
}

pub(super) fn validate_profile_metadata(input: &DeploymentProfileInput<'_>) -> Result<()> {
    if input.schema_id != PROD_OPS_DEPLOYMENT_PROFILE_SCHEMA {
        return Err(Failure::invalid_harness(format!(
            "unsupported production profile schema id {}; expected {PROD_OPS_DEPLOYMENT_PROFILE_SCHEMA}",
            input.schema_id
        )));
    }
    if input.schema_version != PRODUCTION_PROFILE_SCHEMA_VERSION {
        return Err(Failure::invalid_harness(format!(
            "unsupported production profile schema version {}; expected {PRODUCTION_PROFILE_SCHEMA_VERSION}",
            input.schema_version
        )));
    }
    if input.source_language != PRODUCTION_PROFILE_SOURCE_LANGUAGE {
        return Err(Failure::invalid_harness(format!(
            "unsupported production profile source language {}; expected {PRODUCTION_PROFILE_SOURCE_LANGUAGE}",
            input.source_language
        )));
    }
    validate_text_field(Label("profile identity"), input.profile_identity)?;
    if input.profile_identity != input.profile_name {
        return Err(Failure::invalid_harness("production profile identity must match profile name"));
    }
    validate_content_ref(input.profile_ref)
        .map_err(|error| Failure::invalid_harness(format!("invalid production profile ref: {error}")))?;
    debug_assert_eq!(input.schema_id, PROD_OPS_DEPLOYMENT_PROFILE_SCHEMA);
    debug_assert_eq!(input.profile_identity, input.profile_name);
    Ok(())
}

pub(super) fn validate_text_field(label: Label<'_>, value: &str) -> Result<()> {
    let field = format!("production readiness {}", label.0);
    molten_preserves_shell::validate_non_blank(value, molten_preserves_shell::FieldLabel(&field))
}

pub(super) fn validate_text_slice(label: &str, values: &[String]) -> Result<()> {
    string_values(label, values).map(|_| ())
}

pub(super) fn validate_diagnostics(values: &[String]) -> Result<()> {
    string_values("diagnostic", values).map(|_| ())
}

pub(super) fn validate_ref_slice(label: &str, refs: &[String]) -> Result<()> {
    if refs.len() > MAX_PROD_REFS {
        return Err(Failure::invalid_harness(format!(
            "production readiness {label} ref count {} exceeds bound {MAX_PROD_REFS}",
            refs.len()
        )));
    }
    for reference in refs {
        validate_content_ref(reference).map_err(|error| {
            Failure::invalid_harness(format!("invalid production readiness {label} ref {reference}: {error}"))
        })?;
    }
    Ok(())
}

pub(super) fn require_pass_refs(label: &str, refs: &[String], decision: Decision<'_>) -> Result<()> {
    validate_ref_slice(label, refs)?;
    if is_pass(decision.0) && refs.is_empty() {
        Err(Failure::invalid_harness(format!(
            "passing production readiness receipt requires at least one {label} ref"
        )))
    } else {
        Ok(())
    }
}

pub(super) fn require_non_empty_refs(label: &str, refs: &[String]) -> Result<()> {
    validate_ref_slice(label, refs)?;
    if refs.is_empty() {
        Err(Failure::invalid_harness(format!("production readiness receipt requires at least one {label} ref")))
    } else {
        Ok(())
    }
}

pub(super) fn require_pass_texts(label: &str, values: &[String], decision: Decision<'_>) -> Result<()> {
    validate_text_slice(label, values)?;
    if is_pass(decision.0) && values.is_empty() {
        Err(Failure::invalid_harness(format!(
            "passing production readiness receipt requires at least one {label}"
        )))
    } else {
        Ok(())
    }
}

pub(super) fn require_pass_coverage(label: &str, groups: &[&[String]], decision: Decision<'_>) -> Result<()> {
    if is_pass(decision.0) && groups.iter().all(|group| group.is_empty()) {
        Err(Failure::invalid_harness(format!("passing production readiness receipt requires {label} coverage")))
    } else {
        Ok(())
    }
}

pub(super) fn require_pass_metric_bound(label: &str, bound: MetricBound, decision: Decision<'_>) -> Result<()> {
    if is_pass(decision.0) && bound.actual > bound.maximum {
        Err(Failure::invalid_harness(format!(
            "passing production readiness {label} {} exceeds bound {}",
            bound.actual, bound.maximum
        )))
    } else {
        Ok(())
    }
}

pub(super) fn ref_values(label: &str, refs: &[String]) -> Result<Vec<IoValue>> {
    validate_ref_slice(label, refs)?;
    Ok(refs.iter().map(string).collect())
}

pub(super) fn string_values(label: &str, values: &[String]) -> Result<Vec<IoValue>> {
    if values.len() > MAX_PROD_TEXTS {
        return Err(Failure::invalid_harness(format!(
            "production readiness {label} count {} exceeds bound {MAX_PROD_TEXTS}",
            values.len()
        )));
    }
    let mut output = Vec::with_capacity(values.len());
    for value in values {
        validate_text_field(Label(label), value)?;
        output.push(string(value));
    }
    Ok(output)
}
