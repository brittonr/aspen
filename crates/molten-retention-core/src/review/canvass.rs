//! The stored artifacts that match one candidate's object and filters.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::review::survey::*;

type Listed<E> = crate::failure::Result<Vec<String>, crate::failure::PortError<E>>;

/// The sorted, deduplicated matching references of every scanned directory.
pub(crate) struct MatchRefs {
    pins: Vec<String>,
    admissions: Vec<String>,
    remote_clearances: Vec<String>,
    remote_clearance_imports: Vec<String>,
    gc_plans: Vec<String>,
    gc_applies: Vec<String>,
    gc_executes: Vec<String>,
    gc_audits: Vec<String>,
    receipts: Vec<String>,
    tombstones: Vec<String>,
}

impl MatchRefs {
    /// Scans every evidence directory in the order the shell always scanned them.
    pub(crate) fn collect<S: crate::port::Store + ?Sized>(
        store: &S,
        filter: &CandidateExplainInput<'_>,
    ) -> crate::failure::Result<Self, crate::failure::PortError<S::Error>> {
        let pins = pins(store, filter)?;
        let admissions = admissions(store, filter)?;
        let remote_clearances = clearances(store, filter)?;
        let remote_clearance_imports = imports(store, &remote_clearances)?;
        Ok(Self {
            pins,
            admissions,
            remote_clearances,
            remote_clearance_imports,
            gc_plans: plans(store, filter)?,
            gc_applies: applies(store, filter)?,
            gc_executes: executions(store, filter)?,
            gc_audits: audits(store, filter)?,
            receipts: receipts(store, filter)?,
            tombstones: tombstones(store, filter)?,
        })
    }

    pub(crate) fn lists(&self) -> EvidenceLists<'_> {
        EvidenceLists {
            pins: &self.pins,
            admissions: &self.admissions,
            remote_clearances: &self.remote_clearances,
            remote_clearance_imports: &self.remote_clearance_imports,
            gc_plans: &self.gc_plans,
            gc_applies: &self.gc_applies,
            gc_executes: &self.gc_executes,
            gc_audits: &self.gc_audits,
            receipts: &self.receipts,
            tombstones: &self.tombstones,
        }
    }
}

/// The directory scanned for matching references and the label its bound denial names.
#[derive(Clone, Copy)]
struct Listing {
    directory: crate::port::Directory,
    label: &'static str,
}

impl Listing {
    fn new(directory: crate::port::Directory, label: &'static str) -> Self {
        Self { directory, label }
    }
}

/// What a stored artifact says about its object; `None` facts are not filtered on.
struct Facts<'a> {
    object_ref: &'a str,
    object_kind: &'a str,
    retention_class: &'a str,
    action: Option<&'a str>,
    subsystem: Option<&'a str>,
}

/// Old `CandidateFilter::matches_object` / `matches_retention` / `matches_gc`.
fn admits(filter: &CandidateExplainInput<'_>, facts: &Facts<'_>) -> bool {
    let is_object = facts.object_ref == filter.object_ref
        && filter.object_kind.is_none_or(|expected| expected == facts.object_kind)
        && filter.retention_class.is_none_or(|expected| expected == facts.retention_class);
    let is_action = facts.action.is_none_or(|action| filter.action.is_none_or(|expected| expected == action));
    let is_subsystem = facts
        .subsystem
        .is_none_or(|subsystem| filter.subsystem.is_none_or(|expected| expected == subsystem));
    is_object && is_action && is_subsystem
}

/// Every stored artifact of `listing` that parses and that `select` keeps, sorted and deduplicated.
/// A read or parse failure denies the whole scan.
fn matching_refs<S, T, Parse, Select>(store: &S, listing: Listing, parse: Parse, select: Select) -> Listed<S::Error>
where
    S: crate::port::Store + ?Sized,
    Parse: Fn(&PackedValue) -> crate::failure::Result<T>,
    Select: Fn(&T) -> Option<String>,
{
    let mut refs = Vec::new();
    crate::port::scan(store, listing.directory, |value| {
        let parsed = parse(value)?;
        if let Some(reference) = select(&parsed) {
            crate::guard::push_bounded(&mut refs, reference, crate::vocab::MAX_REFS, listing.label)?;
        }
        Ok(())
    })?;
    refs.sort();
    refs.dedup();
    Ok(refs)
}

fn pins<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::Pins, "retention candidate pins");
    matching_refs(store, listing, crate::holds::anchor::parse_pin, |pin| {
        let facts = Facts {
            object_ref: &pin.object_ref,
            object_kind: &pin.object_kind,
            retention_class: &pin.retention_class,
            action: None,
            subsystem: None,
        };
        admits(filter, &facts).then(|| pin.pin_ref.clone())
    })
}

fn admissions<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::Admissions, "retention candidate admissions");
    matching_refs(store, listing, crate::screen::consent::parse_evidence_admission, |admission| {
        let facts = Facts {
            object_ref: &admission.object_ref,
            object_kind: &admission.object_kind,
            retention_class: &admission.retention_class,
            action: Some(&admission.action),
            subsystem: None,
        };
        admits(filter, &facts).then(|| admission.admission_ref.clone())
    })
}

fn clearances<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::RemoteClearances, "retention candidate remote clearances");
    matching_refs(store, listing, crate::peer::slip::parse_remote_gc_clearance, |clearance| {
        let facts = Facts {
            object_ref: &clearance.object_ref,
            object_kind: &clearance.object_kind,
            retention_class: &clearance.retention_class,
            action: Some(&clearance.action),
            subsystem: None,
        };
        admits(filter, &facts).then(|| clearance.clearance_ref.clone())
    })
}

/// The imports whose clearance is one of the matched remote clearances.
fn imports<S: crate::port::Store + ?Sized>(store: &S, clearance_refs: &[String]) -> Listed<S::Error> {
    let label = "retention candidate remote clearance imports";
    let listing = Listing::new(crate::port::Directory::RemoteClearanceImports, label);
    matching_refs(store, listing, crate::peer::intake::parse_remote_gc_clearance_import, |import| {
        let is_matched = import.clearance_ref.as_ref().is_some_and(|reference| clearance_refs.contains(reference));
        is_matched.then(|| import.import_ref.clone())
    })
}

fn plans<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::GcPlans, "retention candidate GC plans");
    matching_refs(store, listing, crate::sweep::draft::parse_gc_plan, |plan| {
        let facts = Facts {
            object_ref: &plan.object_ref,
            object_kind: &plan.object_kind,
            retention_class: &plan.retention_class,
            action: Some(&plan.action),
            subsystem: Some(&plan.subsystem),
        };
        admits(filter, &facts).then(|| plan.plan_ref.clone())
    })
}

fn applies<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::GcApplies, "retention candidate GC applies");
    matching_refs(store, listing, crate::sweep::commit::parse_gc_apply, |apply| {
        let facts = Facts {
            object_ref: &apply.object_ref,
            object_kind: &apply.object_kind,
            retention_class: &apply.retention_class,
            action: Some(&apply.action),
            subsystem: Some(&apply.subsystem),
        };
        admits(filter, &facts).then(|| apply.apply_ref.clone())
    })
}

fn executions<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::GcExecutes, "retention candidate GC executions");
    matching_refs(store, listing, crate::sweep::launch::parse_gc_execution_gate, |execute| {
        let facts = Facts {
            object_ref: &execute.object_ref,
            object_kind: &execute.object_kind,
            retention_class: &execute.retention_class,
            action: Some(&execute.action),
            subsystem: Some(&execute.subsystem),
        };
        admits(filter, &facts).then(|| execute.execution_ref.clone())
    })
}

fn audits<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::GcAudits, "retention candidate GC audits");
    matching_refs(store, listing, crate::sweep::trail::parse_gc_audit, |audit| {
        let facts = Facts {
            object_ref: &audit.object_ref,
            object_kind: &audit.object_kind,
            retention_class: &audit.retention_class,
            action: Some(&audit.action),
            subsystem: Some(&audit.subsystem),
        };
        admits(filter, &facts).then(|| audit.audit_ref.clone())
    })
}

fn receipts<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::Receipts, "retention candidate receipts");
    matching_refs(store, listing, crate::holds::verdict::parse_receipt, |receipt| {
        let facts = Facts {
            object_ref: &receipt.object_ref,
            object_kind: &receipt.object_kind,
            retention_class: &receipt.retention_class,
            action: Some(&receipt.action),
            subsystem: None,
        };
        admits(filter, &facts).then(|| receipt.receipt_ref.clone())
    })
}

fn tombstones<S: crate::port::Store + ?Sized>(store: &S, filter: &CandidateExplainInput<'_>) -> Listed<S::Error> {
    let listing = Listing::new(crate::port::Directory::Tombstones, "retention candidate tombstones");
    matching_refs(store, listing, crate::holds::verdict::parse_tombstone, |tombstone| {
        let facts = Facts {
            object_ref: &tombstone.object_ref,
            object_kind: &tombstone.object_kind,
            retention_class: &tombstone.retention_class,
            action: Some(&tombstone.action),
            subsystem: None,
        };
        admits(filter, &facts).then(|| tombstone.tombstone_ref.clone())
    })
}
