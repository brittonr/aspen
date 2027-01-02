//! Plan and task admission, the source-gate binding, task outcomes, rollback, and impact sets.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use std::collections::*;

use super::fixtures::*;
use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn refused(input: &UpgradePlanInput) -> String {
    let mut gates = FixedGate::passing(PARITY_VALIDATION_REF);
    crate::migrations::upgrade_plan_value(input, &mut gates).expect_err("plan refused").to_string()
}

#[test]
fn plans_bind_every_source_gate_to_the_session_subject() {
    let mut gates = FixedGate::passing(PARITY_VALIDATION_REF);
    let input = plan_input(surface_tasks(), vec![old()]);
    crate::migrations::upgrade_plan_value(&input, &mut gates).expect("plan");
    let subject = crate::migrations::source_gate_subject_ref("parity-upgrade", &[old(), new()]);
    assert_eq!(gates.subjects, vec![subject]);

    let mut missing = input.clone();
    missing.source_gate_receipt_values.clear();
    assert_eq!(refused(&missing), "upgrade plan requires strict Octet source gate receipt values");
    let mut denying = FixedGate::passing(PARITY_VALIDATION_REF);
    denying.is_pass = false;
    let denied = crate::migrations::upgrade_plan_value(&input, &mut denying).expect_err("denied gate");
    let expected = format!(
        "upgrade plan source gate validation failed: strict Octet source gate validation {PARITY_VALIDATION_REF} denied"
    );
    assert_eq!(denied, KernelError::invalid_harness(expected));
}

#[test]
fn plans_refuse_missing_tasks_duplicates_and_claims_to_replace_external_workflows() {
    assert_eq!(refused(&plan_input(Vec::new(), vec![old()])), "upgrade plan must contain at least one task");
    let duplicate = vec![
        task(
            TaskSpec {
                task_id: "docs",
                kind: "update-docs",
            },
            (None, None),
            &[],
            &[],
        ),
        task(
            TaskSpec {
                task_id: "docs",
                kind: "update-docs",
            },
            (None, None),
            &[],
            &[],
        ),
    ];
    assert_eq!(refused(&plan_input(duplicate, vec![old()])), "duplicate upgrade task id docs");
    let mut claim = plan_input(surface_tasks(), vec![old()]);
    claim.reason = "compatible with UCM".to_string();
    let expected = "upgrade sessions are coordination evidence only and do not replace external workflows or claim UCM compatibility: compatible with ucm";
    assert_eq!(refused(&claim), expected);
    let mut overlap = plan_input(surface_tasks(), vec![old()]);
    overlap.compatibility.new_refs.push(old());
    assert_eq!(refused(&overlap), "compatibility window old/new refs must be explicit and distinct");
    let mut no_policy = plan_input(surface_tasks(), vec![old()]);
    no_policy.policy_refs.clear();
    assert_eq!(refused(&no_policy), "upgrade policy refs cannot be empty");
}

#[test]
fn a_parsed_cutover_needs_a_transcript_rerun() {
    let tasks = vec![task(
        TaskSpec {
            task_id: "cutover",
            kind: "cutover",
        },
        both(),
        &[],
        &[],
    )];
    let mut gates = FixedGate::passing(PARITY_VALIDATION_REF);
    let value = crate::migrations::upgrade_plan_value(&plan_input(tasks, vec![old()]), &mut gates).expect("built");
    let refused = crate::migrations::parse_upgrade_plan(&value).expect_err("no transcript rerun");
    assert_eq!(refused.to_string(), "upgrade cutover requires a transcript-rerun task before cutover");
}

#[test]
fn task_shapes_are_admitted_per_kind() {
    let shape = |kind: &str, refs, reversible: bool| {
        let mut input = task(TaskSpec { task_id: "t", kind }, refs, &[], &[]);
        input.reversible = reversible;
        crate::migrations::upgrade_task_value(&input).map(|_| ()).map_err(|error| error.to_string())
    };
    assert_eq!(
        shape("move-name", (Some(old()), None), true),
        Err("upgrade task kind move-name requires from/to refs".to_string())
    );
    assert_eq!(
        shape("migrate-storage", both(), true),
        Err("storage migration upgrade task cannot claim reversible rollback".to_string())
    );
    assert_eq!(
        shape("migrate-storage", (None, Some(new())), false),
        Err("storage migration upgrade task requires recipe/source refs".to_string())
    );
    assert_eq!(
        shape("cleanup", (None, None), false),
        Err("cleanup upgrade task requires an artifact ref".to_string())
    );
    assert_eq!(shape("cleanup", (None, Some(new())), false), Ok(()));
    let unsupported = shape("rewrite-history", (None, None), true).expect_err("unsupported kind");
    assert!(
        unsupported.starts_with("unsupported upgrade task kind rewrite-history; expected one of [\"install-artifact\""),
        "{unsupported}"
    );
}

#[test]
fn decided_outcomes_pass_only_with_their_evidence() {
    let outcome = |input| {
        let mut gates = FixedGate::passing(PARITY_VALIDATION_REF);
        let plan_value =
            crate::migrations::upgrade_plan_value(&plan_input(vec![input], vec![old()]), &mut gates).expect("plan");
        let plan = crate::migrations::parse_upgrade_plan(&plan_value).expect("parse");
        super::fixtures::decided(&plan, &plan.tasks[0].task_id)
    };
    let migration = outcome(task(
        TaskSpec {
            task_id: "schema",
            kind: "migrate-schema",
        },
        both(),
        &[],
        &[],
    ));
    let expected = [
        "migration task lacks migration receipt evidence",
        "migration task lacks policy evidence",
    ];
    assert_eq!((migration.decision, migration.diagnostics), ("deny", expected.map(String::from).to_vec()));
    let bridge = outcome(task(
        TaskSpec {
            task_id: "bridge",
            kind: "install-protocol-bridge",
        },
        both(),
        &["gate"],
        &[],
    ));
    assert_eq!((bridge.decision, bridge.diagnostics.len()), ("pass", 0));
    let deprecate = outcome(task(
        TaskSpec {
            task_id: "deprecate",
            kind: "deprecate",
        },
        (None, None),
        &["review"],
        &[],
    ));
    assert_eq!(deprecate.checks[0], ("artifact-exact-ref-bound", "fail"));
}

#[test]
fn rollback_moves_only_reversible_metadata() {
    let plan_ref = test_ref("plan");
    let parsed = |input: crate::migrations::UpgradeTaskInput| crate::migrations::UpgradeTask {
        task_id: input.task_id,
        kind: input.kind,
        subject: input.subject,
        from_ref: input.from_ref,
        to_ref: input.to_ref,
        precondition_refs: input.precondition_refs,
        postcondition_refs: input.postcondition_refs,
        reversible: input.reversible,
    };
    let mut irreversible = parsed(task(
        TaskSpec {
            task_id: "alias",
            kind: "compatibility-alias",
        },
        both(),
        &[],
        &[],
    ));
    irreversible.reversible = false;
    let denied = crate::migrations::rollback_decision(&plan_ref, &irreversible).expect("decision");
    assert_eq!((denied.outcome.decision, denied.pointer), ("deny", None));
    let alias = crate::migrations::rollback_decision(
        &plan_ref,
        &parsed(task(
            TaskSpec {
                task_id: "alias",
                kind: "compatibility-alias",
            },
            both(),
            &[],
            &[],
        )),
    );
    let pointer = alias.expect("decision").pointer.expect("alias pointer moves back");
    let pointer = crate::migrations::parse_name_pointer(&pointer).expect("pointer");
    assert_eq!((pointer.artifact_ref, pointer.previous_ref), (old(), Some(new())));
}

#[test]
fn impact_closes_over_artifacts_naming_impacted_refs() {
    let (seed, dependent, transitive) = (test_ref("seed"), test_ref("dependent"), test_ref("transitive"));
    let artifacts = [
        (transitive.clone(), format!("<uses \"{dependent}\">")),
        (dependent.clone(), format!("<uses \"{seed}\">")),
        (test_ref("other"), "<unrelated>".to_string()),
    ];
    let impacted: BTreeSet<String> =
        crate::migrations::impacted_refs(std::slice::from_ref(&seed), &artifacts).into_iter().collect();
    assert_eq!(impacted, BTreeSet::from([seed, dependent, transitive]));
    let refused = crate::migrations::validate_impact_seeds(&["not-a-ref".to_string()]).expect_err("seed");
    assert!(refused.to_string().starts_with("impact seed ref must be a canonical content ref"), "{refused}");
}
