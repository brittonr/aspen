//! Identity, metadata, and status-condition validation for declarative resource records.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Validate the identity and metadata of a canonical resource record.
pub fn validate_resource_record(resource: &ResourceRecord) -> Result<ResourceRecord> {
    validate_non_empty(&resource.resource_type, FieldLabel("resource type"))?;
    require_ref(&resource.resource_ref, FieldLabel("resource ref"))?;
    require_ref(&resource.scope_ref, FieldLabel("scope ref"))?;
    validate_scoped_name(&resource.name)?;
    if resource.generation == 0 {
        return Err(ResourceError::Denied(Denial::ZeroGeneration));
    }
    require_ref(&resource.desired_ref, FieldLabel("desired ref"))?;
    if let Some(observed_ref) = resource.observed_ref.as_deref() {
        require_ref(observed_ref, FieldLabel("observed ref"))?;
    }
    validate_metadata(&resource.metadata)?;
    require_refs(&resource.evidence_refs, "evidence ref")?;
    Ok(resource.clone())
}

/// Validate resource metadata bounds and label/annotation shapes.
pub fn validate_metadata(metadata: &ResourceMetadata) -> Result<()> {
    ensure_count_at_most("label", metadata.labels.len(), CountLimit(MAX_LABEL_COUNT))?;
    for (key, value) in &metadata.labels {
        validate_label_key(key)?;
        validate_label_value(value)?;
    }
    ensure_count_at_most("annotation", metadata.annotations.len(), CountLimit(MAX_ANNOTATION_COUNT))?;
    for (key, value) in &metadata.annotations {
        validate_annotation_key(key)?;
        validate_annotation_value(value)?;
    }
    ensure_count_at_most("owner ref", metadata.owner_refs.len(), CountLimit(MAX_OWNER_REFS))?;
    for owner_ref in &metadata.owner_refs {
        require_ref(&owner_ref.resource_ref, FieldLabel("owner resource ref"))?;
        validate_non_empty(&owner_ref.resource_type, FieldLabel("owner resource type"))?;
    }
    ensure_count_at_most("finalizer", metadata.finalizers.len(), CountLimit(MAX_FINALIZERS))?;
    for finalizer in &metadata.finalizers {
        validate_non_empty(finalizer, FieldLabel("finalizer"))?;
    }
    ensure_count_at_most("metadata evidence ref", metadata.evidence_refs.len(), CountLimit(MAX_EVIDENCE_REFS))?;
    debug_assert!(metadata.labels.len() <= MAX_LABEL_COUNT);
    debug_assert!(metadata.finalizers.len() <= MAX_FINALIZERS);
    require_refs(&metadata.evidence_refs, "metadata evidence ref")
}

/// Validate a status condition against the current resource generation.
pub fn validate_status_condition(condition: &StatusCondition, current_generation: u64) -> Result<()> {
    if condition.observed_generation > current_generation {
        return Err(ResourceError::Denied(Denial::ObservedGenerationAhead {
            observed: condition.observed_generation,
            current: current_generation,
        }));
    }
    if condition.evidence_refs.is_empty() {
        return Err(ResourceError::Denied(Denial::MissingConditionEvidence));
    }
    require_refs(&condition.evidence_refs, "condition evidence ref")?;
    if let Some(observed_ref) = condition.observed_state_ref.as_deref() {
        require_ref(observed_ref, FieldLabel("observed state ref"))?;
    }
    validate_non_empty(&condition.condition_type, FieldLabel("condition type"))?;
    validate_non_empty(&condition.reason, FieldLabel("condition reason"))?;
    validate_non_empty(&condition.message, FieldLabel("condition message"))
}

impl ResourceIdentity {
    /// Validate identity fields.
    pub fn validate(&self) -> Result<()> {
        validate_non_empty(&self.resource_type, FieldLabel("resource type"))?;
        require_ref(&self.scope_ref, FieldLabel("scope ref"))?;
        validate_scoped_name(&self.scoped_name)
    }
}

/// Validate a scoped resource name: non-empty, bounded, lowercase ASCII, digits, `-` and `.`.
pub fn validate_scoped_name(name: &str) -> Result<()> {
    validate_non_empty(name, FieldLabel("scoped name"))?;
    ensure_identifier_length(FieldLabel("scoped name"), name, MAX_SCOPED_NAME_LENGTH)?;
    ensure_characters(FieldLabel("scoped name"), name, |c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.'
    })
}

fn validate_label_key(key: &str) -> Result<()> {
    validate_non_empty(key, FieldLabel("label key"))?;
    ensure_identifier_length(FieldLabel("label key"), key, MAX_LABEL_KEY_LENGTH)?;
    ensure_characters(FieldLabel("label key"), key, |c| {
        c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' || c == '/'
    })
}

fn validate_label_value(value: &str) -> Result<()> {
    ensure_value_length(FieldLabel("label value"), value, MAX_LABEL_VALUE_LENGTH)?;
    ensure_characters(FieldLabel("label value"), value, |c| {
        c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_'
    })
}

fn validate_annotation_key(key: &str) -> Result<()> {
    validate_non_empty(key, FieldLabel("annotation key"))?;
    ensure_identifier_length(FieldLabel("annotation key"), key, MAX_ANNOTATION_KEY_LENGTH)
}

fn validate_annotation_value(value: &str) -> Result<()> {
    ensure_value_length(FieldLabel("annotation value"), value, MAX_ANNOTATION_VALUE_LENGTH)
}

/// Refuse an identifier longer than `maximum` bytes, echoing it in the refusal.
fn ensure_identifier_length(subject: FieldLabel, value: &str, maximum: usize) -> Result<()> {
    if value.len() <= maximum {
        return Ok(());
    }
    Err(ResourceError::Field(FieldError::TooLong {
        subject: subject.0,
        maximum,
        value: Some(value.to_owned()),
    }))
}

/// Refuse a free-form value longer than `maximum` bytes without echoing it.
fn ensure_value_length(subject: FieldLabel, value: &str, maximum: usize) -> Result<()> {
    if value.len() <= maximum {
        return Ok(());
    }
    Err(ResourceError::Field(FieldError::TooLong {
        subject: subject.0,
        maximum,
        value: None,
    }))
}

/// Refuse `value` when any character falls outside the admitted alphabet.
fn ensure_characters(subject: FieldLabel, value: &str, is_admitted: impl Fn(char) -> bool) -> Result<()> {
    if value.chars().all(is_admitted) {
        return Ok(());
    }
    Err(ResourceError::Field(FieldError::InvalidCharacters {
        subject: subject.0,
        value: value.to_owned(),
    }))
}
