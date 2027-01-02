// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! GC plans and the shared fixtures of the lifecycle checks: admissions and remote clearances
//! built by the kernel encoders and stored in a [`MemoryStore`].

mod audit;
mod closure;
mod forge;
mod gate;
mod lifecycle;
mod replay;

use super::*;
use crate::failure::*;
use crate::port::*;
use crate::screen::dossier::*;
use crate::sweep::chain::*;
use crate::sweep::commit::*;
use crate::sweep::draft::*;
use crate::sweep::launch::*;
use crate::sweep::trail::*;
use crate::vocab::*;

const KIND: &str = "chunk";
const SUBSYSTEM: &str = "ledger-gc";

/// A store seeded with passing admissions (and, for remote fixtures, a remote-GC admission and a
/// peer clearance) for one object, and the destructive evidence citing them.
struct Fixture {
    store: MemoryStore,
    object_ref: String,
    evidence: DestructiveEvidence,
}

struct Seed<'a> {
    label: &'a str,
    requester_ref: &'a str,
    object_ref: &'a str,
}

#[derive(Clone)]
struct Flow {
    plan: GcPlan,
    apply: GcApply,
    execution: GcExecutionGate,
    audit: GcAudit,
}

fn seed_admission(store: &mut MemoryStore, seed: &Seed<'_>, kind: &str, remote_refs: &[String]) -> String {
    let bound_refs = [token(&format!("{}-{kind}", seed.label))];
    let value = crate::screen::consent::evidence_admission_value(&crate::screen::consent::EvidenceAdmissionInput {
        kind,
        decision: "pass",
        requester_ref: seed.requester_ref,
        object_ref: seed.object_ref,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        bound_refs: &bound_refs,
        retained_refs: &[],
        remote_refs,
        is_reference_index_complete: true,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("admission value");
    let inserted = store.insert(Directory::Admissions, &value);
    debug_assert!(inserted.starts_with("blake3:"));
    debug_assert!(!kind.is_empty());
    inserted
}

fn local_fixture(label: &str) -> Fixture {
    let mut store = MemoryStore::default();
    let requester_ref = token(&format!("{label}-requester"));
    let object_ref = token(&format!("{label}-object"));
    let seed = Seed {
        label,
        requester_ref: &requester_ref,
        object_ref: &object_ref,
    };
    let policy = seed_admission(&mut store, &seed, ADMISSION_KIND_POLICY, &[]);
    let authority = seed_admission(&mut store, &seed, ADMISSION_KIND_AUTHORITY, &[]);
    let support = seed_admission(&mut store, &seed, ADMISSION_KIND_SUPPORTING_EVIDENCE, &[]);
    let index = seed_admission(&mut store, &seed, ADMISSION_KIND_REFERENCE_INDEX, &[]);
    let evidence = DestructiveEvidence {
        requester_ref: Some(requester_ref.clone()),
        policy_refs: vec![policy],
        authority_refs: vec![authority],
        evidence_refs: vec![support],
        reference_index_refs: vec![index],
        is_reference_index_complete: true,
        ..DestructiveEvidence::default()
    };
    debug_assert!(evidence.is_reference_index_complete);
    debug_assert!(!evidence.policy_refs.is_empty());
    Fixture {
        store,
        object_ref,
        evidence,
    }
}

fn remote_fixture(label: &str) -> Fixture {
    let mut fixture = local_fixture(label);
    let requester_ref = token(&format!("{label}-requester"));
    let object_ref = fixture.object_ref.clone();
    let remote_ref = token(&format!("{label}-remote"));
    let peer_ref = token(&format!("{label}-peer"));
    let seed = Seed {
        label,
        requester_ref: &requester_ref,
        object_ref: &object_ref,
    };
    let remote_gc =
        seed_admission(&mut fixture.store, &seed, ADMISSION_KIND_REMOTE_GC, core::slice::from_ref(&remote_ref));
    let clearance_evidence = [token(&format!("{label}-clearance"))];
    let clearance = crate::peer::slip::remote_gc_clearance_value(&crate::peer::slip::RemoteGcClearanceInput {
        decision: "pass",
        requester_ref: &requester_ref,
        peer_ref: &peer_ref,
        object_ref: &object_ref,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: &remote_ref,
        policy_ref: &fixture.evidence.policy_refs[0],
        authority_ref: &fixture.evidence.authority_refs[0],
        evidence_refs: &clearance_evidence,
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("clearance value");
    let clearance_ref = fixture.store.insert(Directory::RemoteClearances, &clearance);
    fixture.evidence.remote_peer_refs = vec![peer_ref];
    fixture.evidence.remote_refs = vec![remote_ref];
    fixture.evidence.remote_gc_refs = vec![remote_gc];
    fixture.evidence.remote_clearance_refs = vec![clearance_ref];
    debug_assert!(!fixture.evidence.remote_refs.is_empty());
    debug_assert!(!fixture.evidence.remote_clearance_refs.is_empty());
    fixture
}

fn plan_with(fixture: &Fixture, evidence: &DestructiveEvidence) -> GcPlan {
    plan_gc(&fixture.store, &GcPlanInput {
        subsystem: SUBSYSTEM,
        object_ref: &fixture.object_ref,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence,
    })
    .expect("plan")
}

/// Stores an apply outcome in the order the shell writes it.
fn persist(store: &mut MemoryStore, outcome: &GcApplyOutcome) {
    store.insert(Directory::GcPlans, &outcome.recomputed.value);
    if let Some(evaluation) = &outcome.evaluation {
        store.insert(Directory::Receipts, &evaluation.receipt.value);
        if let Some(tombstone) = &evaluation.tombstone {
            store.insert(Directory::Tombstones, &tombstone.value);
        }
    }
    store.insert(Directory::GcApplies, &outcome.apply.value);
}

fn stored_apply(fixture: &mut Fixture) -> (GcPlan, GcApplyOutcome) {
    let plan = plan_with(fixture, &fixture.evidence);
    fixture.store.insert(Directory::GcPlans, &plan.value);
    let outcome = apply_gc_plan(&fixture.store, &plan.plan_ref).expect("apply");
    persist(&mut fixture.store, &outcome);
    (plan, outcome)
}

fn gate_input<'a>(object_ref: &'a str, apply_ref: Option<&'a str>) -> GcExecutionGateInput<'a> {
    GcExecutionGateInput {
        subsystem: SUBSYSTEM,
        action: ACTION_DELETE,
        object_ref,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref,
    }
}

fn passing_flow(fixture: &mut Fixture) -> Flow {
    let (plan, outcome) = stored_apply(fixture);
    let input = gate_input(&fixture.object_ref, Some(&outcome.apply.apply_ref));
    let execution = gate_gc_execution(&fixture.store, &input).expect("execution gate");
    fixture.store.insert(Directory::GcExecutes, &execution.value);
    let audit = audit_gc_execution(&fixture.store, &execution.execution_ref).expect("audit");
    Flow {
        plan,
        apply: outcome.apply,
        execution,
        audit,
    }
}

fn sorted(mut notes: Vec<String>) -> Vec<String> {
    notes.sort();
    notes
}

fn texts(notes: &[&str]) -> Vec<String> {
    notes.iter().map(|note| (*note).to_string()).collect()
}

#[test]
fn plan_passes_with_every_admission_and_clearance() {
    let mut fixture = remote_fixture("plan-pass");
    let plan = plan_with(&fixture, &fixture.evidence);
    assert_eq!(plan.decision, "pass");
    assert_eq!(plan.diagnostics, Vec::<String>::new());
    assert_eq!(plan.requester_ref, fixture.evidence.requester_ref);
    assert_eq!(plan.evidence, fixture.evidence);
    let names = plan.gates.iter().map(|gate| gate.name.as_str()).collect::<Vec<_>>();
    assert_eq!(names, [
        "requester",
        "policy",
        "authority",
        "supporting-evidence",
        "reference-index",
        "local-retention",
        "remote-gc",
        "remote-clearance",
        "evidence-only-boundary",
    ]);
    assert!(plan.gates.iter().all(|gate| gate.decision == "pass"));
    assert_eq!(parse_gc_plan(&plan.value), Ok(plan.clone()));
    fixture.store.insert(Directory::GcPlans, &plan.value);
    assert_eq!(read_gc_plan(&fixture.store, &plan.plan_ref), Ok(plan));
}

#[test]
fn plan_denies_missing_authority() {
    let fixture = local_fixture("plan-authority");
    let mut evidence = fixture.evidence.clone();
    evidence.authority_refs.clear();
    let plan = plan_with(&fixture, &evidence);
    assert_eq!(plan.decision, "deny");
    assert_eq!(plan.diagnostics, texts(&["delete-authority-missing"]));
    let denied = plan.gates.iter().filter(|gate| gate.decision == "deny").map(|gate| gate.name.as_str());
    assert_eq!(denied.collect::<Vec<_>>(), ["authority", "local-retention"]);
}

#[test]
fn plan_denies_incomplete_reference_proof() {
    let fixture = local_fixture("plan-incomplete");
    let mut evidence = fixture.evidence.clone();
    evidence.is_reference_index_complete = false;
    let plan = plan_with(&fixture, &evidence);
    assert_eq!(plan.decision, "deny");
    assert_eq!(plan.diagnostics, texts(&["incomplete-reference-proof"]));
}

#[test]
fn plan_denies_missing_remote_clearance() {
    let fixture = remote_fixture("plan-clearance");
    let mut evidence = fixture.evidence.clone();
    evidence.remote_clearance_refs.clear();
    let plan = plan_with(&fixture, &evidence);
    assert_eq!(plan.decision, "deny");
    let expected = vec![
        "delete-authority-missing".to_string(),
        "remote-cache-refs-present".to_string(),
        "remote-clearance-evidence-missing".to_string(),
        format!("remote-clearance-missing-peer:{}", evidence.remote_peer_refs[0]),
        format!("remote-clearance-missing-remote:{}", evidence.remote_refs[0]),
    ];
    assert_eq!(plan.diagnostics, sorted(expected));
}

#[test]
fn stored_plan_under_another_ref_is_denied() {
    let mut fixture = local_fixture("plan-misfiled");
    let plan = plan_with(&fixture, &fixture.evidence);
    let other_ref = token("misfiled-plan");
    fixture.store.insert_as(Directory::GcPlans, &other_ref, &plan.value);
    assert_eq!(
        read_gc_plan(&fixture.store, &other_ref),
        Err(PortError::Kernel(KernelError::invalid_harness("stored retention GC plan ref mismatch")))
    );
}
