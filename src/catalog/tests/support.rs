//! Registry fixtures, value builders, and the retention GC chain the catalog shell tests share.

pub(super) type IoValue = preserves::IOValue;
pub(super) type Path = std::path::Path;

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

pub(super) fn count_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

pub(super) fn checks_value(names: &[&str]) -> IoValue {
    let checks = names.iter().map(|name| record("check", vec![string(name), string("pass")])).collect();
    record("checks", vec![sequence(checks)])
}

pub(crate) fn parse_text(source: &str) -> IoValue {
    crate::preserves_rail::parse_text(source).expect("parse fixture text")
}

pub(super) fn to_text(value: &IoValue) -> String {
    crate::preserves_rail::to_text(value).expect("render catalog value")
}

pub(super) fn canonical_hash(value: &IoValue) -> String {
    crate::preserves_rail::canonical_hash(value).expect("canonical hash")
}

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("catalog-test-ref", vec![string(label)]))
}

pub(crate) fn temp_dir(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub(crate) fn install_fixture(
    root: &Path,
    kind: &str,
    payload: IoValue,
    dependency_refs: &[String],
    schema_refs: &[String],
) -> crate::artifacts::ArtifactInstall {
    crate::artifacts::install_artifact(root, &crate::artifacts::ArtifactInstallInput {
        kind: kind.to_string(),
        payload,
        schema_refs: schema_refs.to_vec(),
        dependency_refs: dependency_refs.to_vec(),
        effect_manifest_ref: Some(test_ref("effect")),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        installer_ref: test_ref("installer"),
        capability_refs: vec![test_ref("capability")],
    })
    .expect("install fixture")
}

/// A stored retention GC chain for one object.
pub(crate) struct GcCase {
    pub object_ref: String,
    pub plan: crate::retention::GcPlan,
    pub apply: crate::retention::GcApply,
    pub execution: crate::retention::GcExecutionGate,
    pub audit: crate::retention::GcAudit,
}

struct Seed<'a> {
    root: &'a Path,
    label: &'a str,
    subsystem: &'a str,
    requester_ref: String,
    object_ref: String,
}

const OBJECT_KIND: &str = "chunk";

impl Seed<'_> {
    fn admission(&self, kind: &str, suffix: &str) -> String {
        crate::retention::store_evidence_admission(self.root, &crate::retention::EvidenceAdmissionInput {
            kind,
            decision: "pass",
            requester_ref: &self.requester_ref,
            object_ref: &self.object_ref,
            object_kind: OBJECT_KIND,
            retention_class: crate::retention::CLASS_DURABLE_VALUE,
            action: crate::retention::ACTION_DELETE,
            bound_refs: &[test_ref(&format!("{}-{suffix}", self.label))],
            retained_refs: &[],
            remote_refs: &[],
            is_reference_index_complete: true,
            is_current: true,
            revoked_refs: &[],
            diagnostics: &[],
        })
        .expect("store retention GC catalog admission")
        .admission_ref
    }

    fn evidence(&self) -> crate::retention::DestructiveEvidence {
        crate::retention::DestructiveEvidence {
            requester_ref: Some(self.requester_ref.clone()),
            policy_refs: vec![self.admission(crate::retention::ADMISSION_KIND_POLICY, "policy")],
            authority_refs: vec![self.admission(crate::retention::ADMISSION_KIND_AUTHORITY, "authority")],
            evidence_refs: vec![self.admission(crate::retention::ADMISSION_KIND_SUPPORTING_EVIDENCE, "support")],
            retained_refs: Vec::new(),
            remote_peer_refs: Vec::new(),
            remote_refs: Vec::new(),
            reference_index_refs: vec![self.admission(crate::retention::ADMISSION_KIND_REFERENCE_INDEX, "index")],
            remote_gc_refs: Vec::new(),
            remote_clearance_refs: Vec::new(),
            is_reference_index_complete: true,
        }
    }

    fn plan(&self) -> crate::retention::GcPlan {
        crate::retention::store_gc_plan(crate::retention::GcPlanInput {
            root: self.root,
            subsystem: self.subsystem,
            object_ref: &self.object_ref,
            object_kind: OBJECT_KIND,
            retention_class: crate::retention::CLASS_DURABLE_VALUE,
            action: crate::retention::ACTION_DELETE,
            evidence: &self.evidence(),
        })
        .expect("store retention GC catalog plan")
    }

    fn execution(&self, apply_ref: &str) -> crate::retention::GcExecutionGate {
        crate::retention::store_gc_execution_gate(crate::retention::GcExecutionGateInput {
            root: self.root,
            subsystem: self.subsystem,
            action: crate::retention::ACTION_DELETE,
            object_ref: &self.object_ref,
            object_kind: OBJECT_KIND,
            retention_class: crate::retention::CLASS_DURABLE_VALUE,
            apply_ref: Some(apply_ref),
        })
        .expect("store retention GC catalog execution")
    }
}

/// Stores a plan, apply, execution gate, and audit for a fresh object under `root`.
pub(crate) fn gc_case(root: &Path, label: &str, subsystem: &str) -> GcCase {
    let seed = Seed {
        root,
        label,
        subsystem,
        requester_ref: test_ref(&format!("{label}-requester")),
        object_ref: test_ref(&format!("{label}-object")),
    };
    let plan = seed.plan();
    let apply = crate::retention::apply_gc_plan(crate::retention::GcApplyFromPlanInput {
        root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply retention GC catalog plan");
    let execution = seed.execution(&apply.apply_ref);
    let audit = crate::retention::audit_gc_execution(crate::retention::GcAuditInput {
        root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit retention GC catalog execution");
    GcCase {
        object_ref: seed.object_ref,
        plan,
        apply,
        execution,
        audit,
    }
}

/// The `IOValue` of a retention kernel value, for ledger import.
pub(crate) fn io(value: &molten_preserves_core::model::PackedValue) -> IoValue {
    crate::preserves_rail::iovalue_from_packed(value).expect("artifact value")
}
