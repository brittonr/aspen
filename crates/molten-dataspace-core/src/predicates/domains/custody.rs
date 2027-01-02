//! The snapshot-authority predicate and its receipt check labels.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::attestation::*;
use super::sets::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const SNAPSHOT_AUTHORITY_PREDICATE: &str = "molten.trellis-runtime.snapshot-authority.v2";
/// Snapshot-authority receipts before the readable-assertions check was relabelled. Their
/// canonical identity is unchanged; they are read only through `parse_snapshot_authority_check`.
const SNAPSHOT_AUTHORITY_V1_PREDICATE: &str = "molten.trellis-runtime.snapshot-authority.v1";
/// The v1 label for the readable-assertions check. The check always compared readable assertions
/// with the admitted references, so this label is only an alias of
/// `ReadableAssertionsSubsetAdmitted`.
const LEGACY_READABLE_ASSERTIONS_LABEL: &str = "readable-assertions-subset-claimed";

/// One check recorded by a snapshot-authority receipt. Each label names the predicate the
/// validator evaluates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SnapshotAuthorityCheck {
    SnapshotRefCanonical,
    AuthorityRefsCanonical,
    ClaimedAuthoritySubsetAdmitted,
    ReadableAssertionsSubsetAdmitted,
    RequestedAssertionsReadableOrRedacted,
}

impl SnapshotAuthorityCheck {
    /// Checks in receipt order.
    pub const ALL: [Self; 5] = [
        Self::SnapshotRefCanonical,
        Self::AuthorityRefsCanonical,
        Self::ClaimedAuthoritySubsetAdmitted,
        Self::ReadableAssertionsSubsetAdmitted,
        Self::RequestedAssertionsReadableOrRedacted,
    ];

    /// Check labels in receipt order.
    const LABELS: [&'static str; 5] = [
        Self::SnapshotRefCanonical.label(),
        Self::AuthorityRefsCanonical.label(),
        Self::ClaimedAuthoritySubsetAdmitted.label(),
        Self::ReadableAssertionsSubsetAdmitted.label(),
        Self::RequestedAssertionsReadableOrRedacted.label(),
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SnapshotRefCanonical => "snapshot-ref-canonical",
            Self::AuthorityRefsCanonical => "snapshot-authority-refs-canonical",
            Self::ClaimedAuthoritySubsetAdmitted => "claimed-authority-subset-admitted",
            Self::ReadableAssertionsSubsetAdmitted => "readable-assertions-subset-admitted",
            Self::RequestedAssertionsReadableOrRedacted => "requested-assertions-readable-or-redacted",
        }
    }
}

/// Predicate version and check label parsed by [`parse_snapshot_authority_check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotAuthorityCheckLabel<'a> {
    pub predicate: &'a str,
    pub label: &'a str,
}

/// Parse one check label from a snapshot-authority receipt with the given predicate version. The
/// v1 readable-assertions label is accepted only in v1 receipts, as an alias of the admitted-set
/// check.
// r[impl molten.runtime_spine.snapshot_receipt_check_label]
pub fn parse_snapshot_authority_check(input: SnapshotAuthorityCheckLabel<'_>) -> Result<SnapshotAuthorityCheck> {
    let SnapshotAuthorityCheckLabel { predicate, label } = input;
    let is_v1 = match predicate {
        SNAPSHOT_AUTHORITY_PREDICATE => false,
        SNAPSHOT_AUTHORITY_V1_PREDICATE => true,
        _ => {
            return Err(KernelError::Predicate(format!("unsupported snapshot authority predicate {predicate}")));
        }
    };
    if is_v1 && label == LEGACY_READABLE_ASSERTIONS_LABEL {
        return Ok(SnapshotAuthorityCheck::ReadableAssertionsSubsetAdmitted);
    }
    SnapshotAuthorityCheck::ALL
        .into_iter()
        .find(|check| check.label() == label)
        .ok_or_else(|| KernelError::Predicate(format!("unsupported snapshot authority check {label}")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeSnapshotAuthorityState {
    pub snapshot_ref: String,
    pub admitted_authority_refs: Vec<String>,
    pub claimed_authority_refs: Vec<String>,
    pub requested_assertion_refs: Vec<String>,
    pub readable_assertion_refs: Vec<String>,
    pub redacted_assertion_refs: Vec<String>,
}

impl RuntimeSnapshotAuthorityState {
    pub fn authority_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-snapshot-authority-state-v1", vec![
            ref_record(molten_preserves_core::view::FieldLabel("snapshot-ref"), &self.snapshot_ref),
            ref_list_value("admitted-authority-refs", &self.admitted_authority_refs),
            ref_list_value("claimed-authority-refs", &self.claimed_authority_refs),
            ref_list_value("requested-assertion-refs", &self.requested_assertion_refs),
            ref_list_value("readable-assertion-refs", &self.readable_assertion_refs),
            ref_list_value("redacted-assertion-refs", &self.redacted_assertion_refs),
        ])
    }
}

pub type SnapshotAuthorityResult = RuntimePredicateResult;

// r[impl molten.runtime_spine.snapshot_receipt_check_label]
pub fn evaluate_snapshot_authority(state: &RuntimeSnapshotAuthorityState) -> SnapshotAuthorityResult {
    let diagnostics = validate_snapshot_authority(state);
    let authority_ref = state.authority_ref();
    let input_value = keyed_input(KeyedInput {
        label: "runtime-predicate-snapshot-authority-input-v1",
        key_label: "authority-ref",
        key: &authority_ref,
        state: state.to_value(),
    });
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: SNAPSHOT_AUTHORITY_PREDICATE,
        input_value,
        state_refs: canonical_state_refs(authority_ref, [state.snapshot_ref.as_str()]),
        checks: &SnapshotAuthorityCheck::LABELS,
        diagnostics,
    })
}

fn validate_snapshot_refs(state: &RuntimeSnapshotAuthorityState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(24);
    diagnostics.extend(noncanonical_diagnostic(&state.snapshot_ref, DiagnosticCode("snapshot-ref-noncanonical")));
    let lists = [
        (&state.admitted_authority_refs, "admitted-authority"),
        (&state.claimed_authority_refs, "claimed-authority"),
        (&state.requested_assertion_refs, "requested-assertion"),
        (&state.readable_assertion_refs, "readable-assertion"),
        (&state.redacted_assertion_refs, "redacted-assertion"),
    ];
    for (refs, field) in lists {
        diagnostics.extend(validate_sorted_content_refs(refs, molten_preserves_core::view::RecordField {
            record: "snapshot",
            field,
        }));
    }
    diagnostics
}

fn validate_snapshot_authority(state: &RuntimeSnapshotAuthorityState) -> Vec<String> {
    let mut diagnostics = validate_snapshot_refs(state);
    let admitted_refs = string_set(&state.admitted_authority_refs);
    let readable_refs = string_set(&state.readable_assertion_refs);
    let redacted_refs = string_set(&state.redacted_assertion_refs);
    if !is_subset(&string_set(&state.claimed_authority_refs), &admitted_refs) {
        diagnostics.push("snapshot-claimed-authority-not-admitted".to_string());
    }
    if !is_subset(&readable_refs, &admitted_refs) {
        diagnostics.push("snapshot-readable-assertion-not-authorized".to_string());
    }
    if has_set_intersection(&readable_refs, &redacted_refs) {
        diagnostics.push("snapshot-assertion-readable-and-redacted".to_string());
    }
    let covered_refs = readable_refs.union(&redacted_refs).copied().collect();
    if !is_subset(&string_set(&state.requested_assertion_refs), &covered_refs) {
        diagnostics.push("snapshot-requested-assertion-uncovered".to_string());
    }
    debug_assert!(covered_refs.len() >= readable_refs.len());
    debug_assert!(covered_refs.len() >= redacted_refs.len());
    normalized(diagnostics)
}
