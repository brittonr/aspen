// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! One row per audit deny condition: each row stores an execution gate whose links break exactly
//! the condition it names, and the audit must report exactly that row's diagnostics. The texts are
//! the pre-extraction shell's (shard `parts/mod/p016` of `src/retention/` at 054b09732).

use super::forge::*;
use super::*;

/// The execution ref a row hands the audit.
type Forge = fn(&mut MemoryStore, &Base) -> String;

fn unchanged_execution(store: &mut MemoryStore, base: &Base) -> String {
    store_execution(store, &base.flow.execution, |_| {})
}

fn denied_execution(store: &mut MemoryStore, base: &Base) -> String {
    let carried = texts(&["carried-execution-note"]);
    store_execution(store, &base.flow.execution, |input| {
        input.decision = "deny";
        input.diagnostics = &carried;
    })
}

fn applyless_execution(store: &mut MemoryStore, base: &Base) -> String {
    store_execution(store, &base.flow.execution, |input| input.apply_ref = None)
}

/// Without an apply the audit falls back to no plan, so both links go.
fn unlinked_execution(store: &mut MemoryStore, base: &Base) -> String {
    store_execution(store, &base.flow.execution, |input| {
        input.apply_ref = None;
        input.plan_ref = None;
    })
}

/// Stores an apply with `edit` and an execution citing it, the passing links otherwise.
fn citing_apply(store: &mut MemoryStore, base: &Base, edit: impl FnOnce(&mut ApplyValueInput<'_>)) -> String {
    let apply_ref = store_apply(store, &base.flow.apply, edit);
    store_execution(store, &base.flow.execution, |input| input.apply_ref = Some(&apply_ref))
}

fn denied_apply(store: &mut MemoryStore, base: &Base) -> String {
    citing_apply(store, base, |input| input.decision = "deny")
}

fn out_of_scope_apply(store: &mut MemoryStore, base: &Base) -> String {
    citing_apply(store, base, |input| input.subsystem = "other-gc")
}

fn apply_with_other_plan(store: &mut MemoryStore, base: &Base) -> String {
    let other = token("other-plan");
    let apply_ref = store_apply(store, &base.flow.apply, |input| input.plan_ref = &other);
    store_execution(store, &base.flow.execution, |input| input.apply_ref = Some(&apply_ref))
}

fn apply_with_other_receipt(store: &mut MemoryStore, base: &Base) -> String {
    let other = token("other-receipt");
    let apply_ref = store_apply(store, &base.flow.apply, |input| input.retention_receipt_ref = Some(&other));
    store_execution(store, &base.flow.execution, |input| input.apply_ref = Some(&apply_ref))
}

fn apply_with_other_tombstone(store: &mut MemoryStore, base: &Base) -> String {
    let other = token("other-tombstone");
    let apply_ref = store_apply(store, &base.flow.apply, |input| input.tombstone_ref = Some(&other));
    store_execution(store, &base.flow.execution, |input| input.apply_ref = Some(&apply_ref))
}

/// Stores the base plan recomputed under `subsystem` with `evidence`, and an apply and an
/// execution that both cite it.
fn citing_plan(store: &mut MemoryStore, base: &Base, subsystem: &str, evidence: &DestructiveEvidence) -> String {
    let plan_ref = store_plan(store, base, subsystem, evidence);
    let apply_ref = store_apply(store, &base.flow.apply, |input| input.plan_ref = &plan_ref);
    store_execution(store, &base.flow.execution, |input| {
        input.apply_ref = Some(&apply_ref);
        input.plan_ref = Some(&plan_ref);
    })
}

fn denied_plan(store: &mut MemoryStore, base: &Base) -> String {
    let mut evidence = base.flow.plan.evidence.clone();
    evidence.authority_refs.clear();
    citing_plan(store, base, SUBSYSTEM, &evidence)
}

fn out_of_scope_plan(store: &mut MemoryStore, base: &Base) -> String {
    citing_plan(store, base, "other-gc", &base.flow.plan.evidence)
}

fn receiptless_execution(store: &mut MemoryStore, base: &Base) -> String {
    store_execution(store, &base.flow.execution, |input| input.retention_receipt_ref = None)
}

fn denied_receipt(store: &mut MemoryStore, base: &Base) -> String {
    let links = relink_receipt(store, base, |input| input.decision = "deny");
    execution_citing(store, base, &links)
}

fn out_of_scope_receipt(store: &mut MemoryStore, base: &Base) -> String {
    let links = relink_receipt(store, base, |input| input.object_kind = "other-kind");
    execution_citing(store, base, &links)
}

fn tombstoneless_execution(store: &mut MemoryStore, base: &Base) -> String {
    store_execution(store, &base.flow.execution, |input| input.tombstone_ref = None)
}

fn out_of_scope_tombstone(store: &mut MemoryStore, base: &Base) -> String {
    let links = relink_tombstone(store, base, |input| input.object_kind = "other-kind");
    execution_citing(store, base, &links)
}

fn misbound_tombstone(store: &mut MemoryStore, base: &Base) -> String {
    let other = token("other-receipt");
    let links = relink_tombstone(store, base, |input| input.receipt_ref = &other);
    execution_citing(store, base, &links)
}

const ROWS: [(&str, Forge, &[&str]); 17] = [
    ("unchanged", unchanged_execution, &[]),
    ("execution not pass", denied_execution, &[
        "carried-execution-note",
        "retention-gc-audit-execution-not-pass",
    ]),
    ("apply missing", applyless_execution, &["retention-gc-audit-apply-missing"]),
    ("plan missing", unlinked_execution, &[
        "retention-gc-audit-apply-missing",
        "retention-gc-audit-plan-missing",
    ]),
    ("apply not pass", denied_apply, &["retention-gc-audit-apply-not-pass"]),
    ("apply scope", out_of_scope_apply, &["retention-gc-audit-apply-scope-mismatch"]),
    ("apply plan", apply_with_other_plan, &["retention-gc-audit-execution-apply-plan-mismatch"]),
    ("apply receipt", apply_with_other_receipt, &["retention-gc-audit-execution-apply-receipt-mismatch"]),
    ("apply tombstone", apply_with_other_tombstone, &[
        "retention-gc-audit-execution-apply-tombstone-mismatch",
    ]),
    ("plan not pass", denied_plan, &["retention-gc-audit-plan-not-pass"]),
    ("plan scope", out_of_scope_plan, &["retention-gc-audit-plan-scope-mismatch"]),
    ("receipt missing", receiptless_execution, &["retention-gc-audit-retention-receipt-missing"]),
    ("receipt not pass", denied_receipt, &["retention-gc-audit-retention-receipt-not-pass"]),
    ("receipt scope", out_of_scope_receipt, &["retention-gc-audit-retention-receipt-scope-mismatch"]),
    ("tombstone missing", tombstoneless_execution, &["retention-gc-audit-tombstone-missing"]),
    ("tombstone scope", out_of_scope_tombstone, &["retention-gc-audit-tombstone-scope-mismatch"]),
    ("tombstone receipt", misbound_tombstone, &["retention-gc-audit-tombstone-receipt-mismatch"]),
];

#[test]
fn reports_exactly_each_deny_row() {
    let (mut fixture, base) = passing_base("audit-rows");
    for (row, forge, expected) in ROWS {
        let execution_ref = forge(&mut fixture.store, &base);
        let audit = audit_gc_execution(&fixture.store, &execution_ref).expect(row);
        let decision = pass_or_deny(expected.is_empty());
        assert_eq!((row, audit.decision.as_str(), audit.diagnostics), (row, decision, texts(expected)));
    }
}
