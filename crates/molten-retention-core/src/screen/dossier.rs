//! The destructive evidence summary: the requester, policy, authority, supporting evidence,
//! retained dependencies, remote copies, and admissions a destructive action cites.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DestructiveEvidence {
    pub requester_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub remote_peer_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub reference_index_refs: Vec<String>,
    pub remote_gc_refs: Vec<String>,
    pub remote_clearance_refs: Vec<String>,
    pub is_reference_index_complete: bool,
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn validate_destructive_evidence(input: &DestructiveEvidence) -> crate::failure::Result<()> {
    require_optional_ref(input.requester_ref.as_deref(), "retention requester ref")?;
    validate_refs(&input.policy_refs, "retention policy ref")?;
    validate_refs(&input.authority_refs, "retention authority ref")?;
    validate_refs(&input.evidence_refs, "retention evidence ref")?;
    validate_refs(&input.retained_refs, "retention retained ref")?;
    validate_refs(&input.remote_peer_refs, "retention remote peer ref")?;
    validate_refs(&input.remote_refs, "retention remote ref")?;
    validate_refs(&input.reference_index_refs, "retention reference-index ref")?;
    validate_refs(&input.remote_gc_refs, "retention remote-gc ref")?;
    validate_refs(&input.remote_clearance_refs, "retention remote clearance ref")
}

/// What the summary is missing for `action`, in the order the plan lists it.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn destructive_evidence_diagnostics(
    input: &DestructiveEvidence,
    action: &str,
) -> crate::failure::Result<Vec<String>> {
    validate_destructive_evidence(input)?;
    validate_action(action)?;
    let is_destructive = is_destructive_action(action);
    let has_remote = !input.remote_refs.is_empty();
    let notes = [
        (input.requester_ref.is_none(), "retention-requester-missing"),
        (input.policy_refs.is_empty(), "retention-policy-missing"),
        (is_destructive && input.authority_refs.is_empty(), "delete-authority-missing"),
        (is_destructive && input.evidence_refs.is_empty(), "retention-evidence-missing"),
        (!input.is_reference_index_complete, "incomplete-reference-proof"),
        (
            is_destructive && input.is_reference_index_complete && input.reference_index_refs.is_empty(),
            "reference-index-evidence-missing",
        ),
        (!input.retained_refs.is_empty(), "retained-dependencies-present"),
        (is_destructive && has_remote && input.remote_gc_refs.is_empty(), "remote-gc-evidence-missing"),
        (
            is_destructive
                && (has_remote || !input.remote_peer_refs.is_empty())
                && input.remote_clearance_refs.is_empty(),
            "remote-clearance-evidence-missing",
        ),
    ];
    let mut diagnostics = Vec::new();
    for (is_missing, note) in notes {
        if is_missing {
            push_note(&mut diagnostics, note, "retention destructive evidence diagnostics")?;
        }
    }
    debug_assert!(diagnostics.len() <= notes.len());
    debug_assert!(input.is_reference_index_complete || !diagnostics.is_empty());
    Ok(diagnostics)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn destructive_evidence_value(input: &DestructiveEvidence) -> crate::failure::Result<PackedValue> {
    validate_destructive_evidence(input)?;
    let requester_value = match input.requester_ref.as_deref() {
        Some(requester_ref) => molten_preserves_core::build::string(requester_ref),
        None => molten_preserves_core::build::record("none", Vec::new()),
    };
    let has_remote_clearance_scope = input.remote_refs.is_empty() && input.remote_peer_refs.is_empty();
    debug_assert_eq!(has_remote_clearance_scope, input.remote_refs.is_empty() && input.remote_peer_refs.is_empty());
    debug_assert!(u64::try_from(input.policy_refs.len()).is_ok_and(|n| n <= MAX_REFS));
    Ok(molten_preserves_core::build::record("retention-evidence-summary-v1", vec![
        tagged("requester", requester_value),
        tagged_texts("policy", &input.policy_refs),
        tagged_texts("authority", &input.authority_refs),
        tagged_texts("evidence", &input.evidence_refs),
        tagged_texts("retained", &input.retained_refs),
        tagged_texts("remote-peer", &input.remote_peer_refs),
        tagged_texts("remote", &input.remote_refs),
        tagged_texts("reference-index", &input.reference_index_refs),
        tagged_texts("remote-gc", &input.remote_gc_refs),
        tagged_texts("remote-clearance", &input.remote_clearance_refs),
        tagged_text(
            molten_preserves_core::view::FieldLabel("reference-index-complete"),
            pass_or_deny(input.is_reference_index_complete),
        ),
        crate::codec::shapes::checks_value(&[
            ("requester-bound", pass_or_deny(input.requester_ref.is_some())),
            ("policy-bound", pass_or_deny(!input.policy_refs.is_empty())),
            ("authority-bound", pass_or_deny(!input.authority_refs.is_empty())),
            ("evidence-bound", pass_or_deny(!input.evidence_refs.is_empty())),
            ("reference-index-bound", pass_or_deny(!input.reference_index_refs.is_empty())),
            ("remote-gc-bound", pass_or_deny(input.remote_refs.is_empty() || !input.remote_gc_refs.is_empty())),
            (
                "remote-clearance-bound",
                pass_or_deny(has_remote_clearance_scope || !input.remote_clearance_refs.is_empty()),
            ),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_destructive_evidence(value: &PackedValue) -> crate::failure::Result<DestructiveEvidence> {
    let message = "expected <retention-evidence-summary-v1 ...>";
    let fields =
        expect_fields(value, molten_preserves_core::view::FieldLabel("retention-evidence-summary-v1"), 12, message)?;
    let [
        requester,
        policy,
        authority,
        evidence,
        retained,
        peers,
        remote,
        index,
        remote_gc,
        clearance,
        complete,
        checks,
    ] = fields
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let evidence = DestructiveEvidence {
        requester_ref: parse_requester(requester)?,
        policy_refs: record_ref_sequence(policy, "policy")?,
        authority_refs: record_ref_sequence(authority, "authority")?,
        evidence_refs: record_ref_sequence(evidence, "evidence")?,
        retained_refs: record_ref_sequence(retained, "retained")?,
        remote_peer_refs: record_ref_sequence(peers, "remote-peer")?,
        remote_refs: record_ref_sequence(remote, "remote")?,
        reference_index_refs: record_ref_sequence(index, "reference-index")?,
        remote_gc_refs: record_ref_sequence(remote_gc, "remote-gc")?,
        remote_clearance_refs: record_ref_sequence(clearance, "remote-clearance")?,
        is_reference_index_complete: record_pass_bool(complete, "reference-index-complete")?,
    };
    parse_checks(checks)?;
    validate_destructive_evidence(&evidence)?;
    debug_assert!(u64::try_from(evidence.policy_refs.len()).is_ok_and(|n| n <= MAX_REFS));
    debug_assert!(u64::try_from(evidence.authority_refs.len()).is_ok_and(|n| n <= MAX_REFS));
    Ok(evidence)
}

/// `<requester <none>>` or `<requester "blake3:...">`.
fn parse_requester(value: &PackedValue) -> crate::failure::Result<Option<String>> {
    let message = "expected retention evidence requester";
    let [inner] = expect_fields(value, molten_preserves_core::view::FieldLabel("requester"), 1, message)? else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    if inner.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let requester_ref = required_string(inner, "retention evidence requester")?;
    require_ref(&requester_ref, molten_preserves_core::view::FieldLabel("retention evidence requester"))?;
    Ok(Some(requester_ref))
}

/// The cited requester, or the synthetic stand-in named by `fallback_label`.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn destructive_requester_ref(input: &DestructiveEvidence, fallback_label: &str) -> crate::failure::Result<String> {
    validate_destructive_evidence(input)?;
    Ok(input.requester_ref.clone().unwrap_or_else(|| synthetic_ref(fallback_label)))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn destructive_has_authority(input: &DestructiveEvidence) -> bool {
    input.requester_ref.is_some() && !input.authority_refs.is_empty()
}
