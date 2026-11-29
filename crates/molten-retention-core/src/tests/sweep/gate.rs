// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! One row per execution-gate deny condition: each row forges exactly the link it names from a
//! passing chain, and the gate must report exactly that row's diagnostics. The texts are the
//! pre-extraction shell's (shard `parts/mod/p015` of `src/retention/` at 054b09732).

use super::forge::*;
use super::*;

/// The apply ref a row hands the gate.
type Forge = fn(&mut MemoryStore, &Base) -> String;

fn unchanged_chain(store: &mut MemoryStore, base: &Base) -> String {
    relink_receipt(store, base, |_| {}).apply_ref
}

fn denied_apply(store: &mut MemoryStore, base: &Base) -> String {
    let carried = texts(&["carried-apply-note"]);
    store_apply(store, &base.flow.apply, |input| {
        input.decision = "deny";
        input.diagnostics = &carried;
    })
}

fn drifted_apply(store: &mut MemoryStore, base: &Base) -> String {
    let drifted = token("drifted-plan");
    store_apply(store, &base.flow.apply, |input| input.recomputed_plan_ref = &drifted)
}

fn out_of_scope_apply(store: &mut MemoryStore, base: &Base) -> String {
    store_apply(store, &base.flow.apply, |input| input.object_kind = "other-kind")
}

fn receiptless_apply(store: &mut MemoryStore, base: &Base) -> String {
    store_apply(store, &base.flow.apply, |input| input.retention_receipt_ref = None)
}

fn denied_receipt(store: &mut MemoryStore, base: &Base) -> String {
    relink_receipt(store, base, |input| input.decision = "deny").apply_ref
}

fn out_of_scope_receipt(store: &mut MemoryStore, base: &Base) -> String {
    relink_receipt(store, base, |input| input.object_kind = "other-kind").apply_ref
}

fn tombstoneless_apply(store: &mut MemoryStore, base: &Base) -> String {
    store_apply(store, &base.flow.apply, |input| input.tombstone_ref = None)
}

fn out_of_scope_tombstone(store: &mut MemoryStore, base: &Base) -> String {
    relink_tombstone(store, base, |input| input.object_kind = "other-kind").apply_ref
}

fn misbound_tombstone(store: &mut MemoryStore, base: &Base) -> String {
    let other = token("other-receipt");
    relink_tombstone(store, base, |input| input.receipt_ref = &other).apply_ref
}

const ROWS: [(&str, Forge, &[&str]); 10] = [
    ("unchanged chain", unchanged_chain, &[]),
    ("apply not pass", denied_apply, &["carried-apply-note", "retention-gc-execute-apply-not-pass"]),
    ("apply plan drift", drifted_apply, &["retention-gc-execute-apply-plan-drift"]),
    ("apply scope", out_of_scope_apply, &["retention-gc-execute-apply-scope-mismatch"]),
    ("receipt missing", receiptless_apply, &["retention-gc-execute-retention-receipt-missing"]),
    ("receipt not pass", denied_receipt, &["retention-gc-execute-retention-receipt-not-pass"]),
    ("receipt scope", out_of_scope_receipt, &["retention-gc-execute-retention-receipt-scope-mismatch"]),
    ("tombstone missing", tombstoneless_apply, &["retention-gc-execute-tombstone-missing"]),
    ("tombstone scope", out_of_scope_tombstone, &["retention-gc-execute-tombstone-scope-mismatch"]),
    ("tombstone receipt", misbound_tombstone, &["retention-gc-execute-tombstone-receipt-mismatch"]),
];

#[test]
fn reports_exactly_each_deny_row() {
    let (mut fixture, base) = passing_base("gate-rows");
    for (row, forge, expected) in ROWS {
        let apply_ref = forge(&mut fixture.store, &base);
        let input = gate_input(&fixture.object_ref, Some(&apply_ref));
        let gate = gate_gc_execution(&fixture.store, &input).expect(row);
        let decision = pass_or_deny(expected.is_empty());
        assert_eq!((row, gate.decision.as_str(), gate.diagnostics), (row, decision, texts(expected)));
    }
}

#[test]
fn reports_an_unreadable_receipt_and_tombstone() {
    let (mut fixture, base) = passing_base("gate-unreadable");
    let input = gate_input(&fixture.object_ref, Some(&base.flow.apply.apply_ref));
    fixture.store.remove(Directory::Receipts, &base.receipt.receipt_ref);
    let receipt = gate_gc_execution(&fixture.store, &input).expect("receipt unreadable");
    let receipt_note = format!(
        "retention-gc-execute-retention-receipt-unreadable:io error: missing receipts/{}",
        base.receipt.receipt_ref
    );
    assert_eq!((receipt.decision.as_str(), receipt.diagnostics), ("deny", vec![receipt_note]));
    fixture.store.insert(Directory::Receipts, &base.receipt.value);
    fixture.store.remove(Directory::Tombstones, &base.tombstone.tombstone_ref);
    let tombstone = gate_gc_execution(&fixture.store, &input).expect("tombstone unreadable");
    let tombstone_note = format!(
        "retention-gc-execute-tombstone-unreadable:io error: missing tombstones/{}",
        base.tombstone.tombstone_ref
    );
    assert_eq!((tombstone.decision.as_str(), tombstone.diagnostics), ("deny", vec![tombstone_note]));
}
