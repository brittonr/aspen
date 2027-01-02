use molten_core::world_operator::*;

pub const WORLD_WORKFLOW_REQUEST_RECORD: &str = "molten-world-workflow-request-v1";
pub const WORLD_WORKFLOW_PLAN_RECORD: &str = "molten-world-workflow-plan-v1";
pub const WORLD_WORKFLOW_RECEIPT_RECORD: &str = "molten-world-workflow-receipt-v1";
pub const WORLD_WORKFLOW_SUMMARY_RECORD: &str = "molten-world-workflow-summary-v1";

const WORLD_OPERATOR_RECORD_CONTEXT: &str = "onixresearch.molten.world-workflow.record.v1";

#[derive(Debug, Clone)]
pub struct CanonicalWorkflowRecord {
    pub kind: &'static str,
    pub record_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

// r[impl molten.world_operator.receipt]
pub fn canonical_workflow_request(
    request: &OpsWorkflowCall,
    plan: &OpsWorkflowBlueprint,
) -> molten_node_host::error::Result<CanonicalWorkflowRecord> {
    core_issues(validate_ops_workflow_request(request), "request")?;
    let mut profiles = request.profiles.clone();
    profiles.sort_by(|left, right| left.profile_ref.cmp(&right.profile_ref));
    let mut observations = request.observations.clone();
    observations.sort_by(|left, right| {
        (left.kind, left.observation_ref.as_str()).cmp(&(right.kind, right.observation_ref.as_str()))
    });
    debug_assert!(!request.request_ref.is_empty());
    debug_assert_eq!(profiles.len(), request.profiles.len());
    canonical(
        CanonicalKind {
            identity_kind: "request",
            record_kind: WORLD_WORKFLOW_REQUEST_RECORD,
        },
        record(WORLD_WORKFLOW_REQUEST_RECORD, vec![
            string(&request.schema),
            field("request-ref", string(&request.request_ref)),
            field("world-ref", string(request.world_ref.as_str())),
            field("branch-id", string(request.branch_id.as_str())),
            field("expected-head", string(request.expected_head.as_str())),
            field("expected-generation", number(request.expected_generation)),
            field("policy-ref", string(request.policy_ref.as_str())),
            field("authority-observation-ref", string(&request.authority_observation_ref)),
            limits_value(&request.limits),
            field("profiles", sequence(profiles.iter().map(profile_value).collect())),
            field("observations", sequence(observations.iter().map(observation_value).collect())),
            field("operations", sequence(plan.operations.iter().map(plan_operation_value).collect())),
        ]),
    )
}

pub fn canonical_workflow_plan(
    plan: &OpsWorkflowBlueprint,
) -> molten_node_host::error::Result<CanonicalWorkflowRecord> {
    if plan.schema != WORLD_WORKFLOW_PLAN_SCHEMA || plan.non_claims != workflow_non_claims() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world workflow plan schema or non-claims are invalid",
        ));
    }
    debug_assert_eq!(plan.schema, WORLD_WORKFLOW_PLAN_SCHEMA);
    debug_assert_eq!(plan.non_claims, workflow_non_claims());
    canonical(
        CanonicalKind {
            identity_kind: "plan",
            record_kind: WORLD_WORKFLOW_PLAN_RECORD,
        },
        record(WORLD_WORKFLOW_PLAN_RECORD, vec![
            string(plan.schema),
            field("plan-ref", string(&plan.plan_ref)),
            field("request-ref", string(&plan.request_ref)),
            field("world-ref", string(plan.world_ref.as_str())),
            field("branch-id", string(plan.branch_id.as_str())),
            field("expected-head", string(plan.expected_head.as_str())),
            field("expected-generation", number(plan.expected_generation)),
            field("policy-ref", string(plan.policy_ref.as_str())),
            field("authority-observation-ref", string(&plan.authority_observation_ref)),
            field("limits-ref", string(&plan.limits_ref)),
            field("operations", sequence(plan.operations.iter().map(plan_operation_value).collect())),
            field("first-blocker", optional_blocker_value(plan.first_blocker.as_ref())),
            non_claims_value(&plan.non_claims),
        ]),
    )
}

pub fn canonical_workflow_receipt(
    receipt: &OpsWorkflowVoucher,
) -> molten_node_host::error::Result<CanonicalWorkflowRecord> {
    let identity = identify_ops_workflow_receipt(receipt).map_err(core_issue)?;
    if receipt.schema != WORLD_WORKFLOW_RECEIPT_SCHEMA
        || receipt.receipt_ref != identity
        || receipt.non_claims != workflow_non_claims()
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world workflow receipt identity or non-claims are invalid",
        ));
    }
    debug_assert_eq!(receipt.schema, WORLD_WORKFLOW_RECEIPT_SCHEMA);
    debug_assert_eq!(receipt.receipt_ref, identity);
    canonical(
        CanonicalKind {
            identity_kind: "receipt",
            record_kind: WORLD_WORKFLOW_RECEIPT_RECORD,
        },
        record(WORLD_WORKFLOW_RECEIPT_RECORD, vec![
            string(receipt.schema),
            field("receipt-ref", string(&receipt.receipt_ref)),
            field("plan-ref", string(&receipt.plan_ref)),
            field("links", sequence(receipt.links.iter().map(receipt_link_value).collect())),
            field("completion", string(receipt.completion.as_str())),
            field("first-blocker", optional_blocker_value(receipt.first_blocker.as_ref())),
            non_claims_value(&receipt.non_claims),
        ]),
    )
}

pub fn canonical_workflow_summary(
    summary: &OpsWorkflowSummary,
) -> molten_node_host::error::Result<CanonicalWorkflowRecord> {
    let identity = identify_ops_workflow_summary(summary).map_err(core_issue)?;
    if summary.schema != WORLD_WORKFLOW_SUMMARY_SCHEMA
        || summary.summary_ref != identity
        || summary.non_claims != workflow_non_claims()
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world workflow summary identity or non-claims are invalid",
        ));
    }
    debug_assert_eq!(summary.schema, WORLD_WORKFLOW_SUMMARY_SCHEMA);
    debug_assert_eq!(summary.summary_ref, identity);
    canonical(
        CanonicalKind {
            identity_kind: "summary",
            record_kind: WORLD_WORKFLOW_SUMMARY_RECORD,
        },
        record(WORLD_WORKFLOW_SUMMARY_RECORD, vec![
            string(summary.schema),
            field("summary-ref", string(&summary.summary_ref)),
            field("plan-ref", string(&summary.plan_ref)),
            field("completion", string(summary.completion.as_str())),
            field("operation-count", usize_value(summary.operation_count)?),
            field("linked-receipt-count", usize_value(summary.linked_receipt_count)?),
            field("first-blocker", optional_blocker_value(summary.first_blocker.as_ref())),
            non_claims_value(&summary.non_claims),
        ]),
    )
}

fn limits_value(limits: &OpsWorkflowLimits) -> preserves::IOValue {
    record("limits", vec![
        field("limits-ref", string(&limits.limits_ref)),
        field("max-operations", usize_value_lossless(limits.max_operations)),
        field("max-dependencies-per-operation", usize_value_lossless(limits.max_dependencies_per_operation)),
        field("max-receipt-links", usize_value_lossless(limits.max_receipt_links)),
        field("max-canonical-bytes", usize_value_lossless(limits.max_canonical_bytes)),
    ])
}

fn profile_value(profile: &OpsProfileCapability) -> preserves::IOValue {
    record("profile", vec![
        field("profile-ref", string(&profile.profile_ref)),
        field("kind", string(profile.kind.as_str())),
        field("status", string(profile.status.as_str())),
        field("status-ref", string(&profile.status_ref)),
    ])
}

fn observation_value(observation: &OpsExpectedObservation) -> preserves::IOValue {
    record("observation", vec![
        field("kind", string(observation.kind.as_str())),
        field("observation-ref", string(&observation.observation_ref)),
        field("subject-ref", string(&observation.subject_ref)),
        field("admitted", boolean(observation.admitted)),
    ])
}

fn plan_operation_value(operation: &OpsOperationBlueprintNode) -> preserves::IOValue {
    record("operation", vec![
        field("operation-id", string(&operation.operation_id)),
        field("kind", string(operation.kind.as_str())),
        field("subject-ref", string(&operation.subject_ref)),
        field("profile-ref", string(&operation.profile_ref)),
        field("dependencies", sequence(operation.dependencies.iter().map(string).collect())),
        field("state", string(operation.state.as_str())),
        field("blocker", optional_blocker_value(operation.blocker.as_ref())),
    ])
}

fn receipt_link_value(link: &OpsVoucherLink) -> preserves::IOValue {
    record("link", vec![
        field("operation-id", string(&link.operation_id)),
        field("kind", string(link.kind.as_str())),
        field("owner", string(link.owner.as_str())),
        field("role", string(link.role.as_str())),
        field("component-ref", string(&link.component_ref)),
        field("state", string(link.state.as_str())),
        field("sensitive-material-present", boolean(link.sensitive_material_present)),
        field("claims-authority", boolean(link.claims_authority)),
        field("claims-deletion-authority", boolean(link.claims_deletion_authority)),
    ])
}

fn optional_blocker_value(blocker: Option<&OpsWorkflowBlocker>) -> preserves::IOValue {
    blocker.map_or_else(
        || record("none", Vec::new()),
        |blocker| {
            record("some", vec![record("blocker", vec![
                field("operation-id", string(&blocker.operation_id)),
                field("code", string(blocker.code.as_str())),
                field("evidence-ref", molten_preserves_shell::optional_ref_value(blocker.evidence_ref.as_deref())),
            ])])
        },
    )
}

struct CanonicalKind<'a> {
    identity_kind: &'a str,
    record_kind: &'static str,
}

fn canonical(
    kind: CanonicalKind<'_>,
    value: preserves::IOValue,
) -> molten_node_host::error::Result<CanonicalWorkflowRecord> {
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    if bytes.len() > MAX_WORLD_OPERATOR_CANONICAL_BYTES {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world workflow canonical record exceeds the byte bound",
        ));
    }
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_OPERATOR_RECORD_CONTEXT);
    molten_preserves_shell::hash_length_prefixed_be_str(
        &mut hasher,
        kind.identity_kind,
        molten_preserves_shell::FieldLabel("world workflow identity field"),
    )?;
    molten_preserves_shell::hash_length_prefixed_be_bytes(&mut hasher, &bytes, "world workflow canonical length")?;
    debug_assert!(bytes.len() <= MAX_WORLD_OPERATOR_CANONICAL_BYTES);
    debug_assert!(!kind.identity_kind.is_empty());
    Ok(CanonicalWorkflowRecord {
        kind: kind.record_kind,
        record_ref: format!("blake3:{}", hasher.finalize().to_hex()),
        value,
        bytes,
    })
}

fn core_issues(issues: Vec<OpsWorkflowIssue>, kind: &str) -> molten_node_host::error::Result<()> {
    if issues.is_empty() {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world workflow {kind} denied: {issues:?}"
        )))
    }
}

fn core_issue(issue: OpsWorkflowIssue) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world workflow identity denied: {issue:?}"))
}

fn non_claims_value(non_claims: &[String]) -> preserves::IOValue {
    field("non-claims", sequence(non_claims.iter().map(string).collect()))
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn usize_value(value: usize) -> molten_node_host::error::Result<preserves::IOValue> {
    let value = u64::try_from(value)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("world workflow count exceeds u64"))?;
    Ok(number(value))
}

fn usize_value_lossless(value: usize) -> preserves::IOValue {
    u64::try_from(value).map_or_else(|_| number(u64::MAX), number)
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::record(label, fields)
}
