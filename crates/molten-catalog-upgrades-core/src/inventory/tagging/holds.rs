//! Retention class, pin, reference-index, and GC plan/apply/execute/audit labels.

use molten_preserves_core::model::*;
use molten_retention_core::holds::anchor::*;
use molten_retention_core::holds::reach::*;
use molten_retention_core::holds::standing::*;
use molten_retention_core::sweep::commit::*;
use molten_retention_core::sweep::draft::*;
use molten_retention_core::sweep::launch::*;
use molten_retention_core::sweep::trail::*;

use crate::inventory::tagging::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The stage-independent head of a GC chain record.
struct Stage<'a> {
    stage: &'a str,
    decision: &'a str,
    subsystem: &'a str,
    action: &'a str,
    object_ref: &'a str,
    retention_class: &'a str,
}

impl Stage<'_> {
    fn labels(&self) -> Vec<String> {
        vec![
            format!("retention-gc:{}", self.stage),
            format!("retention-gc-stage:{}", self.stage),
            format!("retention-gc-decision:{}", self.decision),
            format!("retention-gc-subsystem:{}", self.subsystem),
            format!("retention-gc-action:{}", self.action),
            format!("retention-gc-object:{}", self.object_ref),
            format!("retention-gc-class:{}", self.retention_class),
        ]
    }
}

/// Retention class profiles, pins, and reference indexes.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn retention_core_labels(value: &PackedValue) -> Labels {
    if let Ok(profile) = parse_class_profile(value) {
        return Ok(Some(vec![
            "retention:class".to_string(),
            format!("retention-class:{}", profile.class_name),
            format!("retention-policies:{}", profile.policy_refs.len()),
        ]));
    }
    if let Ok(pin) = parse_pin(value) {
        return Ok(Some(vec![
            "retention:pin".to_string(),
            format!("retention-object:{}", pin.object_ref),
            format!("retention-class:{}", pin.retention_class),
            format!("retention-source:{}", pin.source),
        ]));
    }
    if let Ok(index) = parse_reference_index(value) {
        return Ok(Some(vec![
            "retention:index".to_string(),
            format!("retention-object:{}", index.object_ref),
            format!("retention-pins:{}", index.pin_refs.len()),
            format!("retention-complete:{}", index.is_complete),
        ]));
    }
    Ok(None)
}

/// Retention GC plans and applies.
pub fn retention_plan_apply_labels(value: &PackedValue) -> Labels {
    if let Ok(plan) = parse_gc_plan(value) {
        let mut labels = Stage {
            stage: "plan",
            decision: &plan.decision,
            subsystem: &plan.subsystem,
            action: &plan.action,
            object_ref: &plan.object_ref,
            retention_class: &plan.retention_class,
        }
        .labels();
        labels.push(format!("retention-gc-plan:{}", plan.plan_ref));
        return Ok(Some(labels));
    }
    let Ok(apply) = parse_gc_apply(value) else {
        return Ok(None);
    };
    let mut labels = Stage {
        stage: "apply",
        decision: &apply.decision,
        subsystem: &apply.subsystem,
        action: &apply.action,
        object_ref: &apply.object_ref,
        retention_class: &apply.retention_class,
    }
    .labels();
    labels.push(format!("retention-gc-plan:{}", apply.plan_ref));
    labels.push(format!("retention-gc-apply:{}", apply.apply_ref));
    push_optional(&mut labels, "retention-gc-receipt", apply.retention_receipt_ref.as_deref())?;
    push_optional(&mut labels, "retention-gc-tombstone", apply.tombstone_ref.as_deref())?;
    Ok(Some(labels))
}

/// Retention GC execution gates and audits.
pub fn retention_execute_audit_labels(value: &PackedValue) -> Labels {
    if let Ok(execute) = parse_gc_execution_gate(value) {
        let stage = Stage {
            stage: "execute",
            decision: &execute.decision,
            subsystem: &execute.subsystem,
            action: &execute.action,
            object_ref: &execute.object_ref,
            retention_class: &execute.retention_class,
        };
        let refs = [
            &execute.plan_ref,
            &execute.apply_ref,
            &execute.retention_receipt_ref,
            &execute.tombstone_ref,
        ];
        return execution_labels(&stage, &execute.execution_ref, refs.map(Option::as_deref)).map(Some);
    }
    let Ok(audit) = parse_gc_audit(value) else {
        return Ok(None);
    };
    let stage = Stage {
        stage: "audit",
        decision: &audit.decision,
        subsystem: &audit.subsystem,
        action: &audit.action,
        object_ref: &audit.object_ref,
        retention_class: &audit.retention_class,
    };
    let refs = [
        &audit.plan_ref,
        &audit.apply_ref,
        &audit.retention_receipt_ref,
        &audit.tombstone_ref,
    ];
    execution_labels(&stage, &audit.execution_ref, refs.map(Option::as_deref)).map(Some)
}

fn execution_labels(
    stage: &Stage<'_>,
    execution_ref: &str,
    [plan, apply, receipt, tombstone]: [Option<&str>; 4],
) -> crate::failure::Result<Vec<String>> {
    let mut labels = stage.labels();
    labels.push(format!("retention-gc-execution:{execution_ref}"));
    push_optional(&mut labels, "retention-gc-plan", plan)?;
    push_optional(&mut labels, "retention-gc-apply", apply)?;
    push_optional(&mut labels, "retention-gc-receipt", receipt)?;
    push_optional(&mut labels, "retention-gc-tombstone", tombstone)?;
    Ok(labels)
}
