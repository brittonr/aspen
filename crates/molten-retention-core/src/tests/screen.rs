// r[verify molten.resources.no_std_retention_and_resources_kernels]

use molten_preserves_core::model::*;

use super::*;
use crate::failure::*;
use crate::peer::slip::*;
use crate::port::*;
use crate::screen::consent::*;
use crate::screen::dossier::*;
use crate::screen::gatekeeper::*;
use crate::screen::sift::*;
use crate::vocab::*;

mod custody;
mod summary;

const KIND: &str = "blob";

/// One requester deleting one object, with the refs its artifacts bind.
struct Fixture {
    requester: String,
    object: String,
    bound: Vec<String>,
    remote: Vec<String>,
}

fn fixture() -> Fixture {
    Fixture {
        requester: token("requester"),
        object: token("object"),
        bound: vec![token("bound")],
        remote: vec![token("remote")],
    }
}

impl Fixture {
    fn scope(&self) -> AdmissionScope<'_> {
        AdmissionScope {
            requester_ref: Some(self.requester.as_str()),
            object_ref: &self.object,
            object_kind: KIND,
            retention_class: CLASS_DURABLE_VALUE,
            action: ACTION_DELETE,
        }
    }

    fn admission<'a>(&'a self, kind: &'a str) -> EvidenceAdmissionInput<'a> {
        EvidenceAdmissionInput {
            kind,
            decision: "pass",
            requester_ref: &self.requester,
            object_ref: &self.object,
            object_kind: KIND,
            retention_class: CLASS_DURABLE_VALUE,
            action: ACTION_DELETE,
            bound_refs: &self.bound,
            retained_refs: &[],
            remote_refs: &[],
            is_reference_index_complete: true,
            is_current: true,
            revoked_refs: &[],
            diagnostics: &[],
        }
    }
}

fn stored(store: &mut MemoryStore, input: &EvidenceAdmissionInput<'_>) -> String {
    store.insert(Directory::Admissions, &evidence_admission_value(input).expect("admission value"))
}

/// Admits `refs` as `kind` in the fixture scope; `remote-gc` admissions must cover the fixture
/// remote.
fn admit(store: &MemoryStore, fx: &Fixture, refs: &[String], kind: &str) -> RefAdmission {
    let required: &[String] = if kind == ADMISSION_KIND_REMOTE_GC {
        &fx.remote
    } else {
        &[]
    };
    let query = RefsQuery {
        refs,
        expected_kind: kind,
        scope: &fx.scope(),
        required_remote_refs: required,
    };
    admit_evidence_refs(store, &query).expect("admission")
}

#[test]
fn evidence_admission_round_trips_through_the_store() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let input = EvidenceAdmissionInput {
        remote_refs: &fx.remote,
        is_reference_index_complete: false,
        ..fx.admission(ADMISSION_KIND_REMOTE_GC)
    };
    let value = evidence_admission_value(&input).expect("admission value");
    let admission = parse_evidence_admission(&value).expect("parse admission");
    assert_eq!(admission.admission_ref, molten_preserves_core::build::canonical_hash(&value));
    assert_eq!(admission.kind, ADMISSION_KIND_REMOTE_GC);
    assert_eq!(admission.remote_refs, fx.remote);
    assert!(!admission.is_reference_index_complete);
    assert!(admission.is_current);
    let admission_ref = stored(&mut store, &input);
    assert_eq!(read_evidence_admission(&store, &admission_ref), Ok(admission));
}

#[test]
fn admission_value_denies_unknown_kinds_and_decisions() {
    let fx = fixture();
    let vibe = fx.admission("vibe");
    assert_eq!(
        evidence_admission_value(&vibe),
        Err(KernelError::invalid_harness("unsupported retention admission kind vibe"))
    );
    let maybe = EvidenceAdmissionInput {
        decision: "maybe",
        ..fx.admission(ADMISSION_KIND_POLICY)
    };
    let expected = KernelError::invalid_harness("unsupported retention admission decision maybe");
    assert_eq!(evidence_admission_value(&maybe), Err(expected));
}

#[test]
fn passing_admissions_carry_their_remote_refs() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let input = EvidenceAdmissionInput {
        remote_refs: &fx.remote,
        ..fx.admission(ADMISSION_KIND_REMOTE_GC)
    };
    let admission_ref = stored(&mut store, &input);
    let outcome = admit(&store, &fx, std::slice::from_ref(&admission_ref), ADMISSION_KIND_REMOTE_GC);
    assert_eq!(outcome, RefAdmission {
        diagnostics: Vec::new(),
        admitted_refs: vec![admission_ref],
        remote_refs: fx.remote.clone(),
    });
}

#[test]
fn failed_stale_and_revoked_admissions_are_named() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let input = EvidenceAdmissionInput {
        decision: "deny",
        bound_refs: &[],
        is_current: false,
        revoked_refs: &fx.bound,
        ..fx.admission(ADMISSION_KIND_POLICY)
    };
    let reference = stored(&mut store, &input);
    let outcome = admit(&store, &fx, std::slice::from_ref(&reference), ADMISSION_KIND_POLICY);
    assert_eq!(outcome.diagnostics, [
        format!("policy-admission-not-pass:{reference}"),
        format!("policy-admission-stale:{reference}"),
        format!("policy-admission-revoked:{reference}"),
        format!("policy-admission-empty-bound-refs:{reference}"),
    ]);
    assert!(outcome.admitted_refs.is_empty());
}

#[test]
fn scope_mismatch_is_noted_only_when_nothing_is_admitted() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let elsewhere = EvidenceAdmissionInput {
        action: ACTION_TOMBSTONE,
        ..fx.admission(ADMISSION_KIND_POLICY)
    };
    let mismatched = stored(&mut store, &elsewhere);
    let alone = admit(&store, &fx, std::slice::from_ref(&mismatched), ADMISSION_KIND_POLICY);
    assert_eq!(alone.diagnostics, ["policy-admission-scope-mismatch"]);
    assert!(alone.admitted_refs.is_empty());
    let matching = stored(&mut store, &fx.admission(ADMISSION_KIND_POLICY));
    let mixed = admit(&store, &fx, &[mismatched, matching.clone()], ADMISSION_KIND_POLICY);
    assert!(mixed.diagnostics.is_empty());
    assert_eq!(mixed.admitted_refs, [matching]);
}

#[test]
fn kind_mismatch_forged_and_missing_refs_are_named() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let authority = stored(&mut store, &fx.admission(ADMISSION_KIND_AUTHORITY));
    let forged = token("forged");
    let policy_value = evidence_admission_value(&fx.admission(ADMISSION_KIND_POLICY)).expect("policy value");
    store.insert_as(Directory::Admissions, &forged, &policy_value);
    let missing = token("missing");
    let refs = [authority.clone(), forged.clone(), missing.clone()];
    let outcome = admit(&store, &fx, &refs, ADMISSION_KIND_POLICY);
    assert_eq!(outcome.diagnostics, [
        format!("policy-admission-kind-mismatch:{authority}"),
        format!("policy-admission-ref-mismatch:{forged}"),
        format!("policy-admission-unreadable:{missing}:io error: missing admissions/{missing}"),
    ]);
    assert!(outcome.admitted_refs.is_empty());
}

#[test]
fn index_completeness_and_remote_gc_coverage_are_enforced() {
    let fx = fixture();
    let mut store = MemoryStore::default();
    let incomplete = EvidenceAdmissionInput {
        is_reference_index_complete: false,
        ..fx.admission(ADMISSION_KIND_REFERENCE_INDEX)
    };
    let index = stored(&mut store, &incomplete);
    let index_outcome = admit(&store, &fx, std::slice::from_ref(&index), ADMISSION_KIND_REFERENCE_INDEX);
    assert_eq!(index_outcome.diagnostics, [format!("reference-index-admission-incomplete:{index}")]);
    let uncovered = stored(&mut store, &fx.admission(ADMISSION_KIND_REMOTE_GC));
    let remote_outcome = admit(&store, &fx, std::slice::from_ref(&uncovered), ADMISSION_KIND_REMOTE_GC);
    let remote = &fx.remote[0];
    assert_eq!(remote_outcome.diagnostics, [format!("remote-gc-admission-missing-remote:{uncovered}:{remote}")]);
    assert!(remote_outcome.admitted_refs.is_empty());
}

#[test]
fn has_all_refs_is_vacuous_without_requirements() {
    let fx = fixture();
    assert!(has_all_refs(&[], &[]));
    assert!(has_all_refs(&fx.remote, &[fx.bound[0].clone(), fx.remote[0].clone()]));
    assert!(!has_all_refs(&fx.remote, &fx.bound));
}
