//! Blob-ref job submissions: executables and inputs by content ref, never inline bytes.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const CONTENT_REF_ARITY: u64 = 4;
const SUBMISSION_ARITY: u64 = 15;

/// Refuse a content ref that is not canonical, has no format, or carries a malformed schema ref.
pub fn validate_content_ref_entry(content: &ArtifactContentRef, field: &str) -> Result<()> {
    if content.size_bytes > MAX_JOB_INLINE_BYTES && content.content_ref.is_empty() {
        return Err(WorkflowError::rejected("large job content must use a content ref"));
    }
    validate_ref(&content.content_ref, molten_preserves_core::view::FieldLabel(field))?;
    validate_non_empty(&content.format, molten_preserves_core::view::FieldLabel("job content format"))?;
    validate_optional_ref(content.schema_ref.as_deref(), "job content schema ref")
}

pub fn content_ref_value(content: &ArtifactContentRef) -> Result<PackedValue> {
    validate_content_ref_entry(content, "job content ref")?;
    Ok(record("job-content-ref", vec![
        record("content-ref", vec![string(&content.content_ref)]),
        record("size", vec![u64_value(content.size_bytes)]),
        record("format", vec![string(&content.format)]),
        record("schema", vec![optional_ref_value(content.schema_ref.as_deref())]),
    ]))
}

pub fn parse_content_ref_value(value: &PackedValue) -> Result<ArtifactContentRef> {
    let fields = simple_record_fields(value, "job-content-ref", CONTENT_REF_ARITY)?;
    let size_value = record_inner(&fields[1], "size")?;
    let content = ArtifactContentRef {
        content_ref: record_ref(&fields[0], "content-ref")?,
        size_bytes: required_u64_value(&size_value, "job content size")?,
        format: record_string(&fields[2], "format")?,
        schema_ref: record_optional_ref(&fields[3], "schema")?,
    };
    validate_content_ref_entry(&content, "job content ref")?;
    Ok(content)
}

/// The submission fields every builder and parser checks, in the shell's order.
struct SubmissionFields<'a> {
    job_id: &'a str,
    operation_id: &'a str,
    executable: &'a ArtifactContentRef,
    inputs: &'a [ArtifactContentRef],
    output_mode: &'a str,
    handler_profile: &'a str,
    context_ref: &'a str,
    ref_lists: [(&'a [String], &'static str); 6],
}

fn validate_submission_fields(fields: &SubmissionFields<'_>) -> Result<()> {
    validate_non_empty(fields.job_id, molten_preserves_core::view::FieldLabel("job ref submission job id"))?;
    validate_ref(fields.operation_id, molten_preserves_core::view::FieldLabel("job ref submission operation id"))?;
    validate_content_ref_entry(fields.executable, "job ref executable")?;
    ensure_count_at_most(fields.inputs.len(), MAX_JOB_REFS, "job ref submission inputs")?;
    for content in fields.inputs {
        validate_content_ref_entry(content, "job ref input")?;
    }
    validate_output_mode(fields.output_mode)?;
    validate_blob_ref_handler_profile(fields.handler_profile)?;
    validate_ref(fields.context_ref, molten_preserves_core::view::FieldLabel("job ref authority context ref"))?;
    fields.ref_lists.iter().try_for_each(|(refs, field)| validate_refs(refs, field))
}

fn input_fields<'a>(input: &'a BlobRefSubmissionValueInput<'a>) -> SubmissionFields<'a> {
    SubmissionFields {
        job_id: input.job_id,
        operation_id: input.operation_id,
        executable: &input.executable,
        inputs: &input.inputs,
        output_mode: input.output_mode,
        handler_profile: input.handler_profile,
        context_ref: input.context_ref,
        ref_lists: [
            (input.input_schema_refs, "job ref input schema ref"),
            (input.output_schema_refs, "job ref output schema ref"),
            (input.effect_manifest_refs, "job ref effect manifest ref"),
            (input.policy_refs, "job ref policy ref"),
            (input.provenance_refs, "job ref provenance ref"),
            (input.evidence_refs, "job ref evidence ref"),
        ],
    }
}

fn submission_fields<V>(submission: &BlobRefSubmission<V>) -> SubmissionFields<'_> {
    SubmissionFields {
        job_id: &submission.job_id,
        operation_id: &submission.operation_id,
        executable: &submission.executable,
        inputs: &submission.inputs,
        output_mode: &submission.output_mode,
        handler_profile: &submission.handler_profile,
        context_ref: &submission.context_ref,
        ref_lists: [
            (&submission.input_schema_refs, "job ref input schema ref"),
            (&submission.output_schema_refs, "job ref output schema ref"),
            (&submission.effect_manifest_refs, "job ref effect manifest ref"),
            (&submission.policy_refs, "job ref policy ref"),
            (&submission.provenance_refs, "job ref provenance ref"),
            (&submission.evidence_refs, "job ref evidence ref"),
        ],
    }
}

// r[impl molten.blob_ref_jobs.payload_model]
pub fn blob_ref_submission_value(input: BlobRefSubmissionValueInput<'_>) -> Result<PackedValue> {
    validate_submission_fields(&input_fields(&input))?;
    let input_values = input.inputs.iter().map(content_ref_value).collect::<Result<Vec<_>>>()?;
    debug_assert_eq!(input_values.len(), input.inputs.len());
    debug_assert!(!input.job_id.is_empty());
    Ok(record("job-ref-submission-v1", vec![
        string(molten_preserves_core::schema::JOB_REF_SUBMISSION_SCHEMA),
        record("job-id", vec![string(input.job_id)]),
        record("operation-id", vec![string(input.operation_id)]),
        record("executable", vec![content_ref_value(&input.executable)?]),
        record("inputs", vec![sequence(input_values)]),
        record("output-mode", vec![string(input.output_mode)]),
        record("input-schemas", vec![sorted_refs_value(input.input_schema_refs)]),
        record("output-schemas", vec![sorted_refs_value(input.output_schema_refs)]),
        record("effects", vec![sorted_refs_value(input.effect_manifest_refs)]),
        record("handler-profile", vec![string(input.handler_profile)]),
        record("authority", vec![string(input.context_ref)]),
        record("policy", vec![sorted_refs_value(input.policy_refs)]),
        record("provenance", vec![sorted_refs_value(input.provenance_refs)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        passing_checks(&[
            "content-refs-only",
            "no-inline-large-bytes",
            "handler-profile-declared",
            "authority-context-declared",
            "full-ref-identity",
        ]),
    ]))
}

fn parse_submission_inputs(value: &PackedValue) -> Result<Vec<ArtifactContentRef>> {
    let input_values = record_sequence_values(value, "inputs")?;
    let mut inputs = Vec::with_capacity(input_values.len());
    for input_value in &input_values {
        let content = parse_content_ref_value(input_value)?;
        push_bounded(&mut inputs, content, MAX_JOB_REFS, "job ref submission inputs")?;
    }
    Ok(inputs)
}

/// Parse a submission, refusing inline payload tokens and any field a builder would refuse.
pub fn parse_blob_ref_submission_value(value: &PackedValue) -> Result<BlobRefSubmission> {
    reject_blob_ref_inline_tokens(value)?;
    let fields = top_record(value, "job-ref-submission-v1", SUBMISSION_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_REF_SUBMISSION_SCHEMA,
        molten_preserves_core::view::FieldLabel("job ref submission"),
    )?;
    let checks = parse_checks(&fields[14])?;
    require_check(&checks, "content-refs-only", molten_preserves_core::view::FieldLabel("job ref submission"))?;
    require_check(&checks, "no-inline-large-bytes", molten_preserves_core::view::FieldLabel("job ref submission"))?;
    let executable = parse_content_ref_value(&record_inner(&fields[3], "executable")?)?;
    let inputs = parse_submission_inputs(&fields[4])?;
    let submission = BlobRefSubmission {
        submission_ref: canonical_hash(value),
        job_id: record_string(&fields[1], "job-id")?,
        operation_id: record_ref(&fields[2], "operation-id")?,
        executable,
        inputs,
        output_mode: record_string(&fields[5], "output-mode")?,
        input_schema_refs: record_ref_sequence(&fields[6], "input-schemas")?,
        output_schema_refs: record_ref_sequence(&fields[7], "output-schemas")?,
        effect_manifest_refs: record_ref_sequence(&fields[8], "effects")?,
        handler_profile: record_string(&fields[9], "handler-profile")?,
        context_ref: record_ref(&fields[10], "authority")?,
        policy_refs: record_ref_sequence(&fields[11], "policy")?,
        provenance_refs: record_ref_sequence(&fields[12], "provenance")?,
        evidence_refs: record_ref_sequence(&fields[13], "evidence")?,
        value: value.clone(),
    };
    validate_submission_fields(&submission_fields(&submission))?;
    debug_assert!(!submission.job_id.is_empty());
    debug_assert!(!submission.submission_ref.is_empty());
    Ok(submission)
}
