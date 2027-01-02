use super::*;

pub(super) struct ValueSpec<'a> {
    pub(super) tier: &'a str,
    pub(super) status: &'a str,
}

pub(super) fn value_input(
    spec: ValueSpec<'_>,
    output: Option<IoValue>,
    key: &KeyInput,
    evidence_refs: &[String],
) -> ValueInput {
    ValueInput {
        tier: spec.tier.to_string(),
        status: spec.status.to_string(),
        output,
        dependency_refs: key.dependency_refs.clone(),
        policy_refs: key.policy_refs.clone(),
        evidence_refs: evidence_refs.to_vec(),
        diagnostics: Vec::new(),
    }
}

pub(super) fn apply_ref(
    root: &std::path::Path,
    key_ref: &str,
    evidence: &crate::custody::DestructiveEvidence,
) -> String {
    let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
        root,
        subsystem: "eval-cache-invalidate",
        object_ref: key_ref,
        object_kind: "eval-cache-key",
        retention_class: crate::custody::CLASS_EPHEMERAL_CACHE,
        action: crate::custody::ACTION_TOMBSTONE,
        evidence,
    })
    .expect("store cache invalidation plan");
    crate::custody::apply_gc_plan(crate::custody::GcApplyFromPlanInput {
        root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply cache invalidation plan")
    .apply_ref
}

pub(super) fn retention_evidence(root: &std::path::Path, label: &str) -> crate::custody::DestructiveEvidence {
    let requester_ref = test_ref(&format!("retention-requester-{label}"));
    let summaries = list(root, &ListFilter::default()).expect("list cache for retention evidence");
    let mut policy_refs = Vec::with_capacity(summaries.len());
    let mut authority_refs = Vec::with_capacity(summaries.len());
    let mut evidence_refs = Vec::with_capacity(summaries.len());
    let mut reference_index_refs = Vec::with_capacity(summaries.len());
    for summary in summaries {
        let admit = |kind| {
            store_admission(root, AdmissionInput {
                kind,
                label,
                requester_ref: &requester_ref,
                key_ref: &summary.key_ref,
                remote_refs: &[],
                is_reference_index_complete: true,
            })
        };
        policy_refs.push(admit(crate::custody::ADMISSION_KIND_POLICY));
        authority_refs.push(admit(crate::custody::ADMISSION_KIND_AUTHORITY));
        evidence_refs.push(admit(crate::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE));
        reference_index_refs.push(admit(crate::custody::ADMISSION_KIND_REFERENCE_INDEX));
    }
    debug_assert_eq!(policy_refs.len(), authority_refs.len());
    debug_assert_eq!(evidence_refs.len(), reference_index_refs.len());
    crate::custody::DestructiveEvidence {
        requester_ref: Some(requester_ref),
        policy_refs,
        authority_refs,
        evidence_refs,
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs,
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

pub(super) struct AdmissionInput<'a> {
    pub(super) kind: &'a str,
    pub(super) label: &'a str,
    pub(super) requester_ref: &'a str,
    pub(super) key_ref: &'a str,
    pub(super) remote_refs: &'a [String],
    pub(super) is_reference_index_complete: bool,
}

pub(super) fn store_admission(root: &std::path::Path, input: AdmissionInput<'_>) -> String {
    crate::custody::store_evidence_admission(root, &crate::custody::EvidenceAdmissionInput {
        kind: input.kind,
        decision: "pass",
        requester_ref: input.requester_ref,
        object_ref: input.key_ref,
        object_kind: "eval-cache-key",
        retention_class: crate::custody::CLASS_EPHEMERAL_CACHE,
        action: crate::custody::ACTION_TOMBSTONE,
        bound_refs: &[test_ref(&format!("{}-{}", input.kind, input.label))],
        retained_refs: &[],
        remote_refs: input.remote_refs,
        is_reference_index_complete: input.is_reference_index_complete,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store retention admission")
    .admission_ref
}

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("eval-cache-test-ref", vec![string(label)])).expect("test ref")
}

pub(super) fn temp_dir(name: &str) -> PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub(super) type AtomicU64 = std::sync::atomic::AtomicU64;
pub(super) type Ordering = std::sync::atomic::Ordering;
pub(super) type TestCase = hegel::TestCase;

/// A normative-validation key bound to one ref for each policy, capability, resource, provenance,
/// retention, and evidence context.
pub(super) fn policy_aware_key() -> KeyInput {
    let mut key = key_input(
        KeySpec {
            operation: "normative-validation",
            input_label: "input",
        },
        &[],
    );
    key.policy_refs = vec![test_ref("policy-v1")];
    key.policy_export_refs = vec![test_ref("policy-export-v1")];
    key.capability_refs = vec![test_ref("capability-context-v1")];
    key.revocation_refs = vec![test_ref("revocation-epoch-v1")];
    key.resource_refs = vec![test_ref("resource-profile-v1")];
    key.handler_profile_ref = Some(test_ref("handler-profile-v1"));
    key.provenance_refs = vec![test_ref("provenance-v1")];
    key.source_gate_refs = vec![test_ref("source-gate-v1")];
    key.retention_refs = vec![test_ref("retention-v1")];
    key.evidence_refs = vec![test_ref("supporting-evidence-v1")];
    debug_assert!(!key.policy_refs.is_empty());
    debug_assert!(key.handler_profile_ref.is_some());
    key
}

/// A get whose current admission context equals the context `key` was cached under.
pub(super) fn current_get_input(key: &KeyInput) -> GetInput {
    GetInput {
        current_policy_refs: key.policy_refs.clone(),
        current_policy_export_refs: key.policy_export_refs.clone(),
        current_capability_refs: key.capability_refs.clone(),
        current_revocation_refs: key.revocation_refs.clone(),
        current_resource_refs: key.resource_refs.clone(),
        current_handler_profile_ref: key.handler_profile_ref.clone(),
        current_provenance_refs: key.provenance_refs.clone(),
        current_source_gate_refs: key.source_gate_refs.clone(),
        current_retention_refs: key.retention_refs.clone(),
        current_evidence_refs: key.evidence_refs.clone(),
        ..GetInput::default()
    }
}

/// A hit-validity input whose current admission context equals the context `key` was cached under.
pub(super) fn current_validity_input<'a>(
    key: &'a KeyInput,
    cached: &'a Key,
    value: &'a Value,
) -> CacheHitValidityInput<'a> {
    CacheHitValidityInput {
        current_policy_refs: &key.policy_refs,
        current_policy_export_refs: &key.policy_export_refs,
        current_capability_refs: &key.capability_refs,
        current_revocation_refs: &key.revocation_refs,
        current_resource_refs: &key.resource_refs,
        current_handler_profile_ref: key.handler_profile_ref.as_deref(),
        current_provenance_refs: &key.provenance_refs,
        current_source_gate_refs: &key.source_gate_refs,
        current_retention_refs: &key.retention_refs,
        current_evidence_refs: &key.evidence_refs,
        ..cache_hit_validity_input(cached, value)
    }
}
