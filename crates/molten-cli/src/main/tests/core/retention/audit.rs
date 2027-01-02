use super::*;
use crate::tests::*;

pub(super) fn audit_retention_gc(dir: &Path, root: &Path) {
    let audit_object_ref = synthetic_ref("retention-audit-object").expect("audit object ref");
    let audit_object = RetentionTestObject {
        root,
        label: "retention-audit",
        object_ref: &audit_object_ref,
        object_kind: "encrypted-ref",
        retention_class: molten::custody::CLASS_PRIVATE_SECRET_REF,
        action: molten::custody::ACTION_DELETE,
    };
    let retention_args = retention_args_for_object(audit_object);
    let audit_apply_ref = retention_apply_ref(audit_object, "ledger-gc", &retention_args);
    let audit_execution = store_audit_execution(root, AuditExecutionRefs {
        object_ref: &audit_object_ref,
        apply_ref: &audit_apply_ref,
    });
    let audit_out = dir.join("gc-audit.preserves");
    assert!(!audit_execution.execution_ref.is_empty());
    run_retention_command(RetentionCommand::GcAudit(cli_retention::command::ops::GcAudit {
        root: root.to_path_buf(),
        execution_ref: audit_execution.execution_ref,
        out: Some(audit_out.clone()),
    }))
    .expect("retention gc audit");
    assert!(audit_out.exists());
    assert_audit_receipt(&audit_out, &audit_apply_ref);
    show_retention_artifact(audit_out, "show retention gc audit");
}

struct AuditExecutionRefs<'a> {
    object_ref: &'a str,
    apply_ref: &'a str,
}

fn store_audit_execution(root: &Path, refs: AuditExecutionRefs<'_>) -> molten::custody::GcExecutionGate {
    let audit_execution = molten::custody::store_gc_execution_gate(molten::custody::GcExecutionGateInput {
        root,
        subsystem: "ledger-gc",
        action: molten::custody::ACTION_DELETE,
        object_ref: refs.object_ref,
        object_kind: "encrypted-ref",
        retention_class: molten::custody::CLASS_PRIVATE_SECRET_REF,
        apply_ref: Some(refs.apply_ref),
    })
    .expect("store audit execution gate");
    assert_eq!(audit_execution.decision, "pass");
    audit_execution
}

fn assert_audit_receipt(audit_out: &Path, audit_apply_ref: &str) {
    let audit = molten::custody::parse_gc_audit(&read_preserves_file(audit_out).expect("read retention gc audit"))
        .expect("parse retention gc audit");
    assert_eq!(audit.decision, "pass");
    assert_eq!(audit.apply_ref.as_deref(), Some(audit_apply_ref));
    assert!(audit.retention_receipt_ref.is_some());
    assert!(audit.tombstone_ref.is_some());
}
