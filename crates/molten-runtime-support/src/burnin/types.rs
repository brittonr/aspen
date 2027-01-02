use super::*;

#[derive(Clone, Copy)]
pub(super) struct FieldLabel<'a>(pub(super) &'a str);

#[derive(Clone, Copy)]
pub(super) struct Decision<'a>(pub(super) &'a str);

#[derive(Clone, Copy)]
pub(super) struct CheckStatus(pub(super) &'static str);

#[derive(Clone, Copy)]
pub(super) struct MetricBound {
    pub(super) actual: u64,
    pub(super) maximum: u64,
}

pub(super) type IoValue = preserves::IOValue;
pub(super) type Failure = molten_node_host::error::Failure;
pub(super) type Result<T> = molten_node_host::error::Result<T>;

pub(super) const DURABILITY_SCHEMA: &str = molten_preserves_shell::PROD_SOAK_DURABILITY_SCHEMA;
pub(super) const EVIDENCE_EXPORT_SCHEMA: &str = molten_preserves_shell::PROD_SOAK_EVIDENCE_EXPORT_SCHEMA;
pub(super) const FAULT_CASE_SCHEMA: &str = molten_preserves_shell::PROD_SOAK_FAULT_CASE_SCHEMA;
pub(super) const FAULT_MATRIX_SCHEMA: &str = molten_preserves_shell::PROD_SOAK_FAULT_MATRIX_SCHEMA;
pub(super) const RESOURCE_ENVELOPE_SCHEMA: &str = molten_preserves_shell::PROD_SOAK_RESOURCE_ENVELOPE_SCHEMA;
pub(super) const RUN_SCHEMA: &str = molten_preserves_shell::PROD_SOAK_RUN_SCHEMA;

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

pub(super) fn u64_value(value: u64) -> IoValue {
    molten_preserves_shell::u64_value(value)
}

pub(super) fn validate_content_ref(value: &str) -> Result<()> {
    molten_preserves_shell::validate_content_ref(value)
}

pub(super) const MAX_REFS: usize = 512;
pub(super) const MAX_TEXT_FIELDS: usize = 128;
const _: () = assert!(MAX_REFS <= 100_000);
const _: () = assert!(MAX_TEXT_FIELDS <= 100_000);

pub(super) const REQUIRED_NETWORK_FAULTS: &[&str] = &[
    "delay",
    "drop",
    "partition",
    "rejoin",
    "stale-ticket",
    "wrong-authority",
    "duplicate-operation",
    "conflicting-operation-id",
    "corrupted-transport-receipt",
];

pub struct EvidenceExportInput<'a> {
    pub node: &'a str,
    pub node_evidence_ref: &'a str,
    pub artifact_refs: &'a [String],
    pub log_refs: &'a [String],
}

pub struct RunInput<'a> {
    pub decision: &'a str,
    pub scenario: &'a str,
    pub topology_ref: &'a str,
    pub fault_profile: &'a str,
    pub node_evidence_refs: &'a [String],
    pub peer_ticket_refs: &'a [String],
    pub control_refs: &'a [String],
    pub remote_service_refs: &'a [String],
    pub job_refs: &'a [String],
    pub coordination_refs: &'a [String],
    pub evidence_export_refs: &'a [String],
    pub fault_refs: &'a [String],
    pub durability_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub replay_status: &'a str,
    pub diagnostics: &'a [String],
    pub log_refs: &'a [String],
    pub caveats: &'a [String],
}

pub struct DurabilityInput<'a> {
    pub decision: &'a str,
    pub scenario: &'a str,
    pub queued_control_refs: &'a [String],
    pub recovery_refs: &'a [String],
    pub ledger_refs: &'a [String],
    pub chunk_refs: &'a [String],
    pub retention_refs: &'a [String],
    pub diagnostics: &'a [String],
    pub caveats: &'a [String],
}

pub struct FaultCaseInput<'a> {
    pub decision: &'a str,
    pub scenario: &'a str,
    pub fault_kind: &'a str,
    pub injection: &'a str,
    pub expected_outcome: &'a str,
    pub evidence_refs: &'a [String],
    pub denial_refs: &'a [String],
    pub replay_status: &'a str,
    pub diagnostics: &'a [String],
    pub caveats: &'a [String],
}

pub struct ResourceEnvelopeInput<'a> {
    pub decision: &'a str,
    pub scenario: &'a str,
    pub queue_depth: u64,
    pub max_queue_depth: u64,
    pub receipt_bytes: u64,
    pub max_receipt_bytes: u64,
    pub store_bytes: u64,
    pub max_store_bytes: u64,
    pub delivery_latency_ms: u64,
    pub max_delivery_latency_ms: u64,
    pub recovery_time_ms: u64,
    pub max_recovery_time_ms: u64,
    pub pressure_refs: &'a [String],
    pub denial_refs: &'a [String],
    pub diagnostics: &'a [String],
    pub caveats: &'a [String],
}

pub struct FaultMatrixInput<'a> {
    pub decision: &'a str,
    pub scenario: &'a str,
    pub fault_case_refs: &'a [String],
    pub fault_kinds: &'a [String],
    pub diagnostics: &'a [String],
    pub caveats: &'a [String],
}

pub fn evidence_export_value(input: &EvidenceExportInput<'_>) -> Result<IoValue> {
    validate_text_field(FieldLabel("node"), input.node)?;
    validate_content_ref(input.node_evidence_ref)?;
    validate_ref_slice("evidence export artifact", input.artifact_refs)?;
    validate_ref_slice("evidence export log", input.log_refs)?;
    Ok(record("prod-soak-evidence-export-v1", vec![
        string(EVIDENCE_EXPORT_SCHEMA),
        record("node", vec![string(input.node)]),
        record("node-evidence", vec![string(input.node_evidence_ref)]),
        record("artifacts", vec![sequence(ref_values(input.artifact_refs)?)]),
        record("logs", vec![sequence(ref_values(input.log_refs)?)]),
        record("checks", vec![sequence(vec![
            check_value("node-evidence-bound", CheckStatus("pass")),
            check_value("artifacts-exported", CheckStatus(status(input.artifact_refs.is_empty()))),
            check_value("logs-diagnostic-only", CheckStatus("pass")),
            check_value("export-does-not-grant-authority", CheckStatus("pass")),
        ])]),
    ]))
}

pub fn run_value(input: &RunInput<'_>) -> Result<IoValue> {
    let decision = Decision(input.decision);
    validate_decision(input.decision)?;
    validate_text_field(FieldLabel("scenario"), input.scenario)?;
    validate_content_ref(input.topology_ref)?;
    validate_text_field(FieldLabel("fault profile"), input.fault_profile)?;
    validate_ref_slice("node evidence", input.node_evidence_refs)?;
    validate_ref_slice("peer ticket", input.peer_ticket_refs)?;
    validate_ref_slice("node control", input.control_refs)?;
    validate_ref_slice("remote service", input.remote_service_refs)?;
    validate_ref_slice("job", input.job_refs)?;
    validate_ref_slice("coordination", input.coordination_refs)?;
    validate_ref_slice("evidence export", input.evidence_export_refs)?;
    validate_ref_slice("fault", input.fault_refs)?;
    validate_ref_slice("durability", input.durability_refs)?;
    validate_ref_slice("resource", input.resource_refs)?;
    validate_text_field(FieldLabel("replay status"), input.replay_status)?;
    validate_ref_slice("log", input.log_refs)?;
    validate_pass_category(FieldLabel("node evidence"), input.node_evidence_refs, decision)?;
    validate_pass_category(FieldLabel("peer ticket"), input.peer_ticket_refs, decision)?;
    validate_pass_category(FieldLabel("node control"), input.control_refs, decision)?;
    validate_pass_category(FieldLabel("remote service"), input.remote_service_refs, decision)?;
    validate_pass_category(FieldLabel("job"), input.job_refs, decision)?;
    validate_pass_category(FieldLabel("coordination"), input.coordination_refs, decision)?;
    validate_pass_category(FieldLabel("evidence export"), input.evidence_export_refs, decision)?;
    validate_fault_profile_refs(input.fault_profile, input.fault_refs, decision)?;
    validate_pass_caveats(input.caveats, input.decision)?;
    debug_assert!(!input.scenario.trim().is_empty());
    debug_assert!(!input.topology_ref.trim().is_empty());
    Ok(record("prod-soak-run-v1", vec![
        string(RUN_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("scenario", vec![string(input.scenario)]),
        record("topology", vec![string(input.topology_ref)]),
        record("fault-profile", vec![string(input.fault_profile)]),
        record("node-evidence", vec![sequence(ref_values(input.node_evidence_refs)?)]),
        record("peer-tickets", vec![sequence(ref_values(input.peer_ticket_refs)?)]),
        record("node-control-workflows", vec![sequence(ref_values(input.control_refs)?)]),
        record("remote-service", vec![sequence(ref_values(input.remote_service_refs)?)]),
        record("job-workers", vec![sequence(ref_values(input.job_refs)?)]),
        record("coordination", vec![sequence(ref_values(input.coordination_refs)?)]),
        record("evidence-exports", vec![sequence(ref_values(input.evidence_export_refs)?)]),
        record("faults", vec![sequence(ref_values(input.fault_refs)?)]),
        record("durability", vec![sequence(ref_values(input.durability_refs)?)]),
        record("resources", vec![sequence(ref_values(input.resource_refs)?)]),
        record("replay-status", vec![string(input.replay_status)]),
        record("diagnostics", vec![sequence(string_values(
            "diagnostic",
            input.diagnostics,
            MAX_TEXT_FIELDS,
        )?)]),
        record("logs", vec![sequence(ref_values(input.log_refs)?)]),
        record("caveats", vec![sequence(string_values("soak caveat", input.caveats, MAX_TEXT_FIELDS)?)]),
        record("checks", vec![sequence(vec![
            check_value("production-shaped-child-evidence", CheckStatus("pass")),
            check_value("replay-boundary-explicit", CheckStatus("pass")),
            check_value("live-caveats-explicit", CheckStatus(status(input.caveats.is_empty()))),
            check_value("soak-evidence-does-not-grant-authority", CheckStatus("pass")),
        ])]),
    ]))
}

pub fn durability_value(input: &DurabilityInput<'_>) -> Result<IoValue> {
    let decision = Decision(input.decision);
    validate_decision(input.decision)?;
    validate_text_field(FieldLabel("scenario"), input.scenario)?;
    validate_ref_slice("durability queued control", input.queued_control_refs)?;
    validate_ref_slice("durability recovery", input.recovery_refs)?;
    validate_ref_slice("durability ledger", input.ledger_refs)?;
    validate_ref_slice("durability chunk", input.chunk_refs)?;
    validate_ref_slice("durability retention", input.retention_refs)?;
    validate_pass_category(FieldLabel("queued control"), input.queued_control_refs, decision)?;
    validate_pass_category(FieldLabel("recovery"), input.recovery_refs, decision)?;
    validate_pass_category(FieldLabel("ledger"), input.ledger_refs, decision)?;
    validate_pass_category(FieldLabel("chunk"), input.chunk_refs, decision)?;
    validate_pass_category(FieldLabel("retention"), input.retention_refs, decision)?;
    validate_pass_caveats(input.caveats, input.decision)?;
    debug_assert!(!input.scenario.trim().is_empty());
    debug_assert!(!input.decision.trim().is_empty());
    Ok(record("prod-soak-durability-v1", vec![
        string(DURABILITY_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("scenario", vec![string(input.scenario)]),
        record("queued-control", vec![sequence(ref_values(input.queued_control_refs)?)]),
        record("recovery", vec![sequence(ref_values(input.recovery_refs)?)]),
        record("ledger-readback", vec![sequence(ref_values(input.ledger_refs)?)]),
        record("chunk-artifacts", vec![sequence(ref_values(input.chunk_refs)?)]),
        record("retention-state", vec![sequence(ref_values(input.retention_refs)?)]),
        record("diagnostics", vec![sequence(string_values(
            "durability diagnostic",
            input.diagnostics,
            MAX_TEXT_FIELDS,
        )?)]),
        record("caveats", vec![sequence(string_values(
            "durability caveat",
            input.caveats,
            MAX_TEXT_FIELDS,
        )?)]),
        record("checks", vec![sequence(vec![
            check_value("queued-control-bound", CheckStatus("pass")),
            check_value("recovery-receipts-bound", CheckStatus("pass")),
            check_value("ledger-readback-bound", CheckStatus("pass")),
            check_value("chunk-artifacts-bound", CheckStatus("pass")),
            check_value("retention-state-bound", CheckStatus("pass")),
            check_value("durability-evidence-does-not-grant-authority", CheckStatus("pass")),
        ])]),
    ]))
}
