use molten_core::world_state_oracle::*;

pub const ORACLE_SOURCE_RECORD: &str = "molten-semantic-state-oracle-source-v1";
pub const ORACLE_OBSERVATION_RECORD: &str = "molten-semantic-state-oracle-observation-v1";
pub const ORACLE_COMPARISON_RECORD: &str = "molten-semantic-state-oracle-comparison-v1";
pub const ORACLE_PROJECTION_RECORD: &str = "molten-semantic-state-oracle-projection-v1";

const ORACLE_RECORD_CONTEXT: &str = "onixresearch.molten.semantic-state-oracle.record.v1";
const MAX_ORACLE_RECORD_BYTES: usize = 1_048_576;

pub type CanonicalExternalRecord = molten_preserves_shell::CanonicalRecord;

pub fn canonical_external_source(
    source: &ExternalOriginDescriptor,
) -> molten_node_host::error::Result<CanonicalExternalRecord> {
    let issues = validate_source_descriptor(source);
    if !issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!("oracle source denied: {issues:?}")));
    }
    debug_assert!(issues.is_empty());
    debug_assert!(!source.schema.is_empty());
    canonical(
        "source",
        record(ORACLE_SOURCE_RECORD, vec![
            field("schema", string(&source.schema)),
            field("repository", string(&source.repository)),
            field("source-revision", string(&source.revision)),
            field("adapter-version", string(&source.adapter_version)),
            field("backend-format", string(&source.backend_format)),
            field("imported-scope", sequence(source.imported_scope.iter().map(string).collect())),
            field("build-inputs", sequence(source.build_inputs.iter().map(string).collect())),
            field("notice-refs", sequence(source.notice_refs.iter().map(string).collect())),
            field("contract-refs", sequence(source.contract_refs.iter().map(string).collect())),
            field("remotes-enabled", boolean(source.remotes_enabled)),
            field("vec1-enabled", boolean(source.vec1_enabled)),
            field("build-ref", string(&source.build_ref)),
            field("bounds", bounds_value(source.bounds)?),
        ]),
    )
}

pub fn canonical_external_observation(
    observation: &ExternalSighting,
) -> molten_node_host::error::Result<CanonicalExternalRecord> {
    let issues = validate_observation(observation, ExternalBounds::standard(), RefCheck::Required);
    if !issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "oracle observation denied: {issues:?}"
        )));
    }
    debug_assert!(issues.is_empty());
    debug_assert!(!observation.observation_ref.is_empty());
    canonical(
        "observation",
        record(ORACLE_OBSERVATION_RECORD, vec![
            field("schema", string(&observation.schema)),
            field("observation-ref", string(&observation.observation_ref)),
            field("source-revision", string(&observation.source_revision)),
            field("build-ref", string(&observation.build_ref)),
            field("adapter-ref", string(&observation.adapter_ref)),
            field("case", string(observation.case.as_str())),
            field("branch", optional_string(observation.branch.as_deref())),
            field("rows", sequence(observation.rows.iter().map(row_value).collect())),
            field("outcome", string(observation.outcome.as_str())),
            field("backend-root", optional_string(observation.backend_root.as_deref())),
            field("backend-root-is-global-identity", boolean(observation.backend_root_is_global_identity)),
            field("diagnostics", sequence(observation.diagnostics.iter().map(string).collect())),
            non_claims(&observation.non_claims),
        ]),
    )
}

pub fn canonical_external_comparison(
    comparison: &ExternalComparison,
) -> molten_node_host::error::Result<CanonicalExternalRecord> {
    let issues = validate_external_parity(comparison);
    if !issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!("oracle comparison denied: {issues:?}")));
    }
    canonical(
        "comparison",
        record(ORACLE_COMPARISON_RECORD, vec![
            field("schema", string(&comparison.schema)),
            field("comparison-ref", string(&comparison.comparison_ref)),
            field("expected-ref", string(&comparison.expected_ref)),
            field("observed-ref", string(&comparison.observed_ref)),
            field("decision", string(decision_name(comparison.decision))),
            field("first-divergence", optional_string(comparison.first_divergence.as_deref())),
            field("backend-roots-compared-as-global", boolean(comparison.backend_roots_compared_as_global)),
            non_claims(&comparison.non_claims),
        ]),
    )
}

pub fn canonical_external_projection(
    projection: &ExternalEvidenceProjection,
) -> molten_node_host::error::Result<CanonicalExternalRecord> {
    let issues = validate_external_view(projection);
    if !issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!("oracle projection denied: {issues:?}")));
    }
    debug_assert!(issues.is_empty());
    debug_assert!(!projection.projection_ref.is_empty());
    canonical(
        "projection",
        record(ORACLE_PROJECTION_RECORD, vec![
            field("schema", string(&projection.schema)),
            field("projection-ref", string(&projection.projection_ref)),
            field("consumer", string(projection.consumer.as_str())),
            field("source-revision", string(&projection.source_revision)),
            field("build-ref", string(&projection.build_ref)),
            field("adapter-ref", string(&projection.adapter_ref)),
            field("case", string(projection.case.as_str())),
            field("observation-ref", string(&projection.observation_ref)),
            field("comparison-ref", string(&projection.comparison_ref)),
            field("decision", string(decision_name(projection.decision))),
            field("branch", optional_string(projection.branch.as_deref())),
            field("rows", sequence(projection.rows.iter().map(row_value).collect())),
            field("outcome", string(projection.outcome.as_str())),
            field("backend-root-included", boolean(projection.backend_root_included)),
            field("authority-granted", boolean(projection.authority_granted)),
            field("correctness-proven", boolean(projection.correctness_proven)),
            non_claims(&projection.non_claims),
        ]),
    )
}

fn canonical(kind: &str, value: preserves::IOValue) -> molten_node_host::error::Result<CanonicalExternalRecord> {
    let limit_bytes = u64::try_from(MAX_ORACLE_RECORD_BYTES)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("oracle record byte limit overflow"))?;
    molten_preserves_shell::bounded_keyed_canonical_record(
        molten_preserves_shell::KeyedRecordScope {
            context: ORACLE_RECORD_CONTEXT,
            kind,
        },
        value,
        Some(limit_bytes),
    )
}

fn bounds_value(bounds: ExternalBounds) -> molten_node_host::error::Result<preserves::IOValue> {
    Ok(record("bounds", vec![
        field("max-rows", usize_value(bounds.max_rows)?),
        field("max-key-bytes", usize_value(bounds.max_key_bytes)?),
        field("max-value-bytes", usize_value(bounds.max_value_bytes)?),
        field("max-diagnostics", usize_value(bounds.max_diagnostics)?),
    ]))
}

fn row_value(row: &SemanticLedgerRow) -> preserves::IOValue {
    record("row", vec![field("key", string(&row.key)), field("value", string(&row.value))])
}

fn non_claims(values: &[ExternalNonClaim]) -> preserves::IOValue {
    field("non-claims", sequence(values.iter().map(|value| string(value.as_str())).collect()))
}

fn decision_name(decision: ComparisonDecision) -> &'static str {
    match decision {
        ComparisonDecision::Agreement => "agreement",
        ComparisonDecision::Divergence => "divergence",
        ComparisonDecision::Unsupported => "unsupported",
    }
}

fn optional_string(value: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_string_value(value)
}

fn usize_value(value: usize) -> molten_node_host::error::Result<preserves::IOValue> {
    u64::try_from(value)
        .map(number)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("oracle bound exceeds u64"))
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::record(label, fields)
}
