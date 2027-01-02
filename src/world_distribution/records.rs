use molten_core::world_distribution::*;

const WORLD_DISTRIBUTION_RECORD_CONTEXT: &str = "onixresearch.molten.world-distribution.record.v1";
const SYNC_REQUEST_RECORD: &str = "molten-world-sync-request-v1";
const CLOSURE_PLAN_RECORD: &str = "molten-world-closure-plan-v1";
const CLAIM_ADMISSION_RECORD: &str = "molten-world-claim-exchange-v1";
const RETENTION_REPORT_RECORD: &str = "molten-world-retention-roots-v1";
const SYNC_RECEIPT_RECORD: &str = "molten-world-closure-report-v1";
const REACHABILITY_RECEIPT_RECORD: &str = "molten-world-reachability-receipt-v1";

#[octet::sealed_enum]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncCompleteness {
    Complete,
    Partial,
}

pub type CanonicalReplicaEntry = crate::codec::CanonicalRecord;

pub fn canonical_sync_request(plan: &ReplicaBundlePlan) -> crate::failures::Result<CanonicalReplicaEntry> {
    require_non_claims(&plan.non_claims)?;
    let entry = canonical(
        "sync-request",
        record(SYNC_REQUEST_RECORD, vec![
            field("commit-ref", string(plan.projection.requested.as_str())),
            field(
                "inventory",
                sequence(
                    plan.request
                        .inventory
                        .available
                        .iter()
                        .map(|object| record("dag-object", vec![string(object.kind()), string(object.as_str())]))
                        .collect(),
                ),
            ),
            field("strategy", string(plan.request.strategy.as_str())),
            field("epoch-ref", string(plan.request.epoch_ref.as_str())),
            field("generation", number(plan.request.generation)),
            field("policy-ref", string(plan.request.policy_ref.as_str())),
            field("peers", sequence(plan.request.peers.iter().map(|peer| string(peer.as_str())).collect())),
            field("object-limit", usize_value(plan.request.bounds.max_nodes)?),
            non_claims(),
        ]),
    )?;
    debug_assert!(!entry.record_ref.is_empty());
    debug_assert_eq!(plan.non_claims, mesh_non_claims());
    Ok(entry)
}

pub fn canonical_closure_plan(plan: &ReplicaBundlePlan) -> crate::failures::Result<CanonicalReplicaEntry> {
    require_non_claims(&plan.non_claims)?;
    let entry = canonical(
        "closure-plan",
        record(CLOSURE_PLAN_RECORD, vec![
            field("commit-ref", string(plan.projection.requested.as_str())),
            field("dag-plan-ref", string(plan.shared_plan.plan_ref.as_str())),
            field("complete", boolean(plan.complete)),
            field(
                "missing",
                sequence(
                    plan.missing
                        .iter()
                        .map(|object| {
                            record("world-object", vec![string(object.domain().as_str()), string(object.as_str())])
                        })
                        .collect(),
                ),
            ),
            field("activation-authorized", boolean(plan.activation_authorized)),
            non_claims(),
        ]),
    )?;
    debug_assert!(!entry.record_ref.is_empty());
    debug_assert_eq!(plan.non_claims, mesh_non_claims());
    Ok(entry)
}

pub fn canonical_claim_admission(admission: &ReplicaClaimAdmission) -> crate::failures::Result<CanonicalReplicaEntry> {
    require_non_claims(&admission.non_claims)?;
    let conflict = admission.conflict.as_ref().map_or_else(
        || record("none", Vec::new()),
        |conflict| {
            record("some", vec![record("world-head-conflict", vec![
                string(&conflict.conflict_ref),
                sequence(
                    conflict
                        .members
                        .iter()
                        .map(|member| {
                            record("member", vec![
                                string(member.claim_ref.as_str()),
                                string(member.successor_head.as_str()),
                            ])
                        })
                        .collect(),
                ),
            ])])
        },
    );
    let entry = canonical(
        "claim-admission",
        record(CLAIM_ADMISSION_RECORD, vec![
            field(
                "admitted",
                sequence(admission.admitted.iter().map(|plan| string(plan.claim_ref.as_str())).collect()),
            ),
            field(
                "denied",
                sequence(
                    admission
                        .denied
                        .iter()
                        .map(|denial| {
                            record("denial", vec![
                                string(denial.claim_ref.as_str()),
                                sequence(denial.issues.iter().map(|issue| string(format!("{issue:?}"))).collect()),
                            ])
                        })
                        .collect(),
                ),
            ),
            field("conflict", conflict),
            field(
                "selected-claim",
                admission
                    .selected_claim
                    .as_ref()
                    .map_or_else(|| record("none", Vec::new()), |claim| record("some", vec![string(claim.as_str())])),
            ),
            field("head-mutation-authorized", boolean(admission.head_mutation_authorized)),
            non_claims(),
        ]),
    )?;
    debug_assert!(!entry.record_ref.is_empty());
    debug_assert_eq!(admission.non_claims, mesh_non_claims());
    Ok(entry)
}

pub fn canonical_retention_report(report: &ReplicaKeepReport) -> crate::failures::Result<CanonicalReplicaEntry> {
    require_non_claims(&report.non_claims)?;
    let entry = canonical(
        "retention-report",
        record(RETENTION_REPORT_RECORD, vec![
            field("snapshot-ref", string(&report.snapshot_ref)),
            field("generation-ref", string(&report.generation_ref)),
            field("retained", refs(&report.retained_refs)),
            field("remote", refs(&report.remote_refs)),
            field("evidence", refs(&report.evidence_refs)),
            field(
                "missing-classes",
                sequence(report.missing_classes.iter().map(|class| string(class.as_str())).collect()),
            ),
            field("unresolved-remote", refs(&report.unresolved_remote)),
            field("reference-index-complete", boolean(report.reference_index_complete)),
            field("shared-classification", string(classification(report.shared_classification))),
            field("observation-only", boolean(report.observation_only)),
            field("retention-authorized", boolean(report.retention_authorized)),
            field("deletion-authorized", boolean(report.deletion_authorized)),
            non_claims(),
        ]),
    )?;
    debug_assert!(!entry.record_ref.is_empty());
    debug_assert_eq!(report.non_claims, mesh_non_claims());
    Ok(entry)
}

pub fn canonical_reachability_receipt(report: &ReplicaKeepReport) -> crate::failures::Result<CanonicalReplicaEntry> {
    let roots = canonical_retention_report(report)?;
    canonical(
        "reachability-receipt",
        record(REACHABILITY_RECEIPT_RECORD, vec![
            field("retention-roots-ref", string(&roots.record_ref)),
            field("snapshot-ref", string(&report.snapshot_ref)),
            field("generation-ref", string(&report.generation_ref)),
            field("classification", string(classification(report.shared_classification))),
            field("retained", refs(&report.retained_refs)),
            field("observation-only", boolean(report.observation_only)),
            field("deletion-authorized", boolean(report.deletion_authorized)),
            non_claims(),
        ]),
    )
}

pub fn canonical_sync_receipt(
    plan: &ReplicaBundlePlan,
    dag_receipt_ref: &str,
    completeness: SyncCompleteness,
    verified: u64,
) -> crate::failures::Result<CanonicalReplicaEntry> {
    crate::codec::validate_content_ref(dag_receipt_ref)
        .map_err(|_| crate::failures::Failure::invalid_harness("world sync DAG receipt ref is invalid"))?;
    require_non_claims(&plan.non_claims)?;
    canonical(
        "sync-receipt",
        record(SYNC_RECEIPT_RECORD, vec![
            field("commit-ref", string(plan.projection.requested.as_str())),
            field("dag-plan-ref", string(plan.shared_plan.plan_ref.as_str())),
            field("dag-receipt-ref", string(dag_receipt_ref)),
            field("complete", boolean(completeness == SyncCompleteness::Complete)),
            field("verified", crate::codec::u64_value(verified)),
            field("activation-authorized", boolean(false)),
            non_claims(),
        ]),
    )
}

fn require_non_claims(non_claims: &[String]) -> crate::failures::Result<()> {
    let expected = mesh_non_claims();
    if non_claims != expected {
        return Err(crate::failures::Failure::invalid_harness("world distribution non-claims are incomplete"));
    }
    Ok(())
}

fn classification(value: artifact_binding_core::RetirementClassification) -> &'static str {
    match value {
        artifact_binding_core::RetirementClassification::Retired => "retired",
        artifact_binding_core::RetirementClassification::Live => "live",
        artifact_binding_core::RetirementClassification::Incomplete => "incomplete",
        artifact_binding_core::RetirementClassification::Unknown => "unknown",
    }
}

fn canonical(kind: &str, value: preserves::IOValue) -> crate::failures::Result<CanonicalReplicaEntry> {
    crate::codec::keyed_canonical_record(
        crate::codec::KeyedRecordScope {
            context: WORLD_DISTRIBUTION_RECORD_CONTEXT,
            kind,
        },
        value,
    )
}

fn non_claims() -> preserves::IOValue {
    field("non-claims", sequence(WORLD_DISTRIBUTION_NON_CLAIMS.iter().map(string).collect()))
}

fn refs(values: &[String]) -> preserves::IOValue {
    sequence(values.iter().map(string).collect())
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn usize_value(value: usize) -> crate::failures::Result<preserves::IOValue> {
    let converted = u64::try_from(value)
        .map_err(|_| crate::failures::Failure::invalid_harness("world distribution count exceeds u64"))?;
    Ok(crate::codec::u64_value(converted))
}

fn number(value: u64) -> preserves::IOValue {
    crate::codec::u64_value(value)
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    crate::codec::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    crate::codec::sequence(values)
}

fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    crate::codec::record(label, fields)
}
