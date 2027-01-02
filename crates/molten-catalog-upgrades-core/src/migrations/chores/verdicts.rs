//! What each task kind decides from the task alone, and which kinds the shell must consult its
//! store or ledger for.

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A check name and its `pass`/`fail` status.
pub type UpgradeCheckPair = (&'static str, &'static str);

/// The decision, diagnostics and checks one task execution records in its receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOutcome {
    pub decision: &'static str,
    pub diagnostics: Vec<String>,
    pub checks: Vec<UpgradeCheckPair>,
}

impl TaskOutcome {
    pub fn pass(checks: Vec<UpgradeCheckPair>) -> Self {
        Self {
            decision: "pass",
            diagnostics: Vec::new(),
            checks,
        }
    }

    pub fn deny(diagnostics: Vec<String>, checks: Vec<UpgradeCheckPair>) -> Self {
        Self {
            decision: "deny",
            diagnostics,
            checks,
        }
    }

    /// `pass` when `is_pass`, else `deny` with `diagnostic`.
    fn either(is_pass: bool, diagnostic: &str, checks: Vec<UpgradeCheckPair>) -> Self {
        if is_pass {
            Self::pass(checks)
        } else {
            Self::deny(vec![diagnostic.to_string()], checks)
        }
    }
}

/// How one task executes: decided from the task alone, or by the shell against its store or
/// ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskResolution {
    /// The outcome follows from the task: transcript reruns, migrations, artifact, protocol bridge,
    /// policy and handler updates, docs, and rollback pointers.
    Decided(TaskOutcome),
    /// Publishes an alias pointer (`compatibility-alias`).
    CompatibilityAlias,
    /// Moves a name pointer after checking its current target (`move-name`).
    MoveName,
    /// Reads task status for the readiness decision (`cutover`).
    Cutover,
    /// Consults cleanup admission over the store and ledger (`cleanup`).
    Cleanup,
    /// Reads protocol session gate receipts from the ledger (`drain-sessions`).
    DrainSessions,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn resolve_task(task: &UpgradeTask) -> Result<TaskResolution> {
    Ok(match task.kind.as_str() {
        "compatibility-alias" => TaskResolution::CompatibilityAlias,
        "transcript-rerun" => TaskResolution::Decided(transcript(task)),
        "move-name" => TaskResolution::MoveName,
        "cutover" => TaskResolution::Cutover,
        "migrate-storage" | "migrate-schema" => TaskResolution::Decided(migration(task)),
        "cleanup" => TaskResolution::Cleanup,
        "drain-sessions" => TaskResolution::DrainSessions,
        "replace-artifact" | "install-artifact" | "deprecate" => TaskResolution::Decided(artifact_update(task)),
        "install-protocol-bridge" => TaskResolution::Decided(protocol_bridge(task)),
        "update-policy" | "update-handler-profile" | "update-handler-policy" => {
            TaskResolution::Decided(policy_or_handler_update(task))
        }
        "update-docs" | "rollback-pointer" => TaskResolution::Decided(TaskOutcome::pass(vec![
            ("task-admission", "pass"),
            ("side-effect-boundary", "pass"),
        ])),
        other => return Err(super::admission::unsupported_kind(other)),
    })
}

fn transcript(task: &UpgradeTask) -> TaskOutcome {
    if task.precondition_refs.is_empty() {
        let diagnostic = "transcript rerun task has no transcript, replay, or receipt evidence refs";
        TaskOutcome::deny(vec![diagnostic.to_string()], vec![
            ("transcript-evidence", "fail"),
            ("replay-receipt-required", "fail"),
        ])
    } else {
        TaskOutcome::pass(vec![
            ("transcript-evidence", "pass"),
            ("replay-receipt-required", "pass"),
            ("handler-profile-bound", "pass"),
        ])
    }
}

fn migration(task: &UpgradeTask) -> TaskOutcome {
    let has_recipe = task.to_ref.is_some();
    let has_migration_evidence = !task.postcondition_refs.is_empty();
    let has_policy = !task.precondition_refs.is_empty();
    if has_recipe && has_migration_evidence && has_policy {
        return TaskOutcome::pass(vec![
            ("schema-or-storage-source-ref-bound", "pass"),
            ("migration-recipe-bound", "pass"),
            ("migration-receipt-required", "pass"),
            ("policy-evidence-bound", "pass"),
        ]);
    }
    let gaps = [
        (has_recipe, "migration task lacks executable recipe or target schema ref"),
        (has_migration_evidence, "migration task lacks migration receipt evidence"),
        (has_policy, "migration task lacks policy evidence"),
    ];
    let diagnostics: Vec<String> =
        gaps.iter().filter(|(is_bound, _)| !is_bound).map(|(_, gap)| gap.to_string()).collect();
    debug_assert!(!diagnostics.is_empty());
    debug_assert!(!(has_recipe && has_migration_evidence && has_policy));
    TaskOutcome::deny(diagnostics, vec![
        ("schema-or-storage-source-ref-bound", pass_fail(task.from_ref.is_some())),
        ("migration-recipe-bound", pass_fail(has_recipe)),
        ("migration-receipt-required", pass_fail(has_migration_evidence)),
        ("policy-evidence-bound", pass_fail(has_policy)),
    ])
}

fn has_any_evidence(task: &UpgradeTask) -> bool {
    !task.precondition_refs.is_empty() || !task.postcondition_refs.is_empty()
}

fn artifact_update(task: &UpgradeTask) -> TaskOutcome {
    let has_exact_refs = task.from_ref.is_some() || task.to_ref.is_some();
    let has_review_evidence = has_any_evidence(task);
    let diagnostic = "artifact update requires exact artifact refs and review evidence";
    TaskOutcome::either(has_exact_refs && has_review_evidence, diagnostic, vec![
        ("artifact-exact-ref-bound", pass_fail(has_exact_refs)),
        ("artifact-review-evidence", pass_fail(has_review_evidence)),
        ("side-effect-boundary", "pass"),
    ])
}

fn protocol_bridge(task: &UpgradeTask) -> TaskOutcome {
    let has_protocol_refs = task.from_ref.is_some() && task.to_ref.is_some();
    let has_protocol_evidence = has_any_evidence(task);
    let diagnostic = "protocol bridge requires protocol refs and session gate evidence";
    TaskOutcome::either(has_protocol_refs && has_protocol_evidence, diagnostic, vec![
        ("protocol-ref-bound", pass_fail(has_protocol_refs)),
        ("protocol-session-gate-bound", pass_fail(has_protocol_evidence)),
        ("side-effect-boundary", "pass"),
    ])
}

fn policy_or_handler_update(task: &UpgradeTask) -> TaskOutcome {
    let has_profile_refs = task.from_ref.is_some() && task.to_ref.is_some();
    let has_policy_evidence = has_any_evidence(task);
    let diagnostic = "policy or handler update requires refs plus policy/capability evidence";
    TaskOutcome::either(has_profile_refs && has_policy_evidence, diagnostic, vec![
        ("policy-or-handler-ref-bound", pass_fail(has_profile_refs)),
        ("policy-admission-required", pass_fail(has_policy_evidence)),
        ("capability-admission-required", pass_fail(has_policy_evidence)),
    ])
}
