//! Segment verification diagnostics over the chain index: anchor and head selection, segment
//! contiguity, and the pass/fail/retained decisions each diagnostic kind drives.

use super::index::ChainIndex;
use super::model::ChainDiagnostic;
use super::model::ChainForkPolicy;
use super::model::ChainScope;
use super::validate::validate_append;
use super::validate::validate_genesis;

/// Diagnostic kinds that fail the no-gap predicate and check.
pub const GAP_KINDS: &[&str] = &["gap", "genesis-invalid", "append-invalid", "cycle"];
/// Diagnostic kinds that fail the anchor-descent check.
pub const ANCHOR_KINDS: &[&str] = &["missing-anchor", "anchor-chain-mismatch", "anchor-descent"];
/// Diagnostic kinds that fail the expected-head check.
pub const HEAD_KINDS: &[&str] = &["missing-head", "head-chain-mismatch", "stale-head"];
/// Diagnostic kinds that fail the descends-from-anchor predicate.
pub const DESCENT_KINDS: &[&str] = &[
    "missing-anchor",
    "anchor-chain-mismatch",
    "anchor-descent",
    "missing-head",
    "head-chain-mismatch",
    "stale-head",
];

/// Records why a requested anchor cannot start the segment.
pub fn note_anchor(
    index: &ChainIndex,
    chain: &ChainScope,
    anchor_ref: Option<&str>,
    diagnostics: &mut Vec<ChainDiagnostic>,
) {
    let Some(anchor_ref) = anchor_ref else {
        return;
    };
    let (kind, detail) = match index.links_by_ref.get(anchor_ref) {
        Some(anchor) if &anchor.chain == chain => return,
        Some(_) => ("anchor-chain-mismatch", "anchor link belongs to a different chain scope/id/epoch"),
        None => ("missing-anchor", "anchor link is unavailable in the ledger"),
    };
    diagnostics.push(ChainDiagnostic::new(kind, detail, vec![anchor_ref.to_owned()]));
}

/// The head a verification walks back from: the expected head when it is in the chain, otherwise
/// the first discovered head; records stale, foreign, missing and forked heads.
pub fn select_head_for_verification(
    expected_head: Option<&str>,
    discovered_heads: &[String],
    index: &ChainIndex,
    chain: &ChainScope,
    diagnostics: &mut Vec<ChainDiagnostic>,
) -> Option<String> {
    let Some(expected_head) = expected_head else {
        if discovered_heads.len() > 1 {
            diagnostics.push(ChainDiagnostic::new(
                "fork",
                "chain has multiple current heads under no-fork verification policy",
                discovered_heads.to_vec(),
            ));
        }
        return discovered_heads.first().cloned();
    };
    let refs = vec![expected_head.to_owned()];
    match index.links_by_ref.get(expected_head) {
        Some(head) if &head.chain == chain => {
            if !discovered_heads.iter().any(|head| head == expected_head) {
                diagnostics.push(ChainDiagnostic::new("stale-head", "expected head is not a current chain head", refs));
            }
            Some(expected_head.to_owned())
        }
        Some(_) => {
            diagnostics.push(ChainDiagnostic::new(
                "head-chain-mismatch",
                "expected head belongs to a different chain scope/id/epoch",
                refs,
            ));
            None
        }
        None => {
            diagnostics.push(ChainDiagnostic::new("missing-head", "expected head is unavailable in the ledger", refs));
            None
        }
    }
}

/// Checks that a walked segment starts at the anchor (or a valid genesis) and that each adjacent
/// pair is a valid append.
pub fn validate_verified_segment(
    index: &ChainIndex,
    anchor_ref: Option<&str>,
    verified_links: &[String],
    diagnostics: &mut Vec<ChainDiagnostic>,
) {
    let Some(first_ref) = verified_links.first() else {
        return;
    };
    if let Some(anchor_ref) = anchor_ref {
        if first_ref != anchor_ref {
            diagnostics.push(ChainDiagnostic::new(
                "anchor-descent",
                "verified segment does not begin at requested anchor",
                vec![anchor_ref.to_owned()],
            ));
        }
    } else {
        let Some(first) = index.links_by_ref.get(first_ref) else {
            return;
        };
        if let Err(error) = validate_genesis(first) {
            diagnostics.push(ChainDiagnostic::new(
                "genesis-invalid",
                format!("segment does not begin with a valid genesis link: {error}"),
                vec![first_ref.clone()],
            ));
        }
    }

    for window in verified_links.windows(2) {
        let refs = vec![window[0].clone(), window[1].clone()];
        let (Some(previous), Some(next)) = (index.links_by_ref.get(&window[0]), index.links_by_ref.get(&window[1]))
        else {
            diagnostics.push(ChainDiagnostic::new(
                "gap",
                "verified segment references an unavailable adjacent link",
                refs,
            ));
            continue;
        };
        if let Err(error) = validate_append(previous, next) {
            diagnostics.push(ChainDiagnostic::new(
                "gap",
                format!("adjacent links are not a valid append: {error}"),
                refs,
            ));
        }
    }
}

/// Fork and sequence-conflict diagnostics are fatal only under the reject policy.
pub fn diagnostic_is_fatal(diagnostic: &ChainDiagnostic, fork_policy: ChainForkPolicy) -> bool {
    match diagnostic.kind.as_str() {
        "fork" | "sequence-conflict" => fork_policy.fork_diagnostics_are_fatal(),
        _ => true,
    }
}

/// `fail` when any fatal diagnostic has one of `failing_kinds`, otherwise `pass`.
pub fn predicate_decision(
    diagnostics: &[ChainDiagnostic],
    fork_policy: ChainForkPolicy,
    failing_kinds: &[&str],
) -> &'static str {
    let fails = diagnostics.iter().any(|diagnostic| {
        failing_kinds.contains(&diagnostic.kind.as_str()) && diagnostic_is_fatal(diagnostic, fork_policy)
    });
    if fails { "fail" } else { "pass" }
}

/// `fail` when any diagnostic has one of `failing_kinds`, regardless of policy.
pub fn check_decision(diagnostics: &[ChainDiagnostic], failing_kinds: &[&str]) -> &'static str {
    if diagnostics.iter().any(|diagnostic| failing_kinds.contains(&diagnostic.kind.as_str())) {
        "fail"
    } else {
        "pass"
    }
}

/// The no-fork decision: `pass` without forks, otherwise `fail` or `retained` by policy.
pub fn fork_decision(diagnostics: &[ChainDiagnostic], fork_policy: ChainForkPolicy) -> &'static str {
    let has_fork = diagnostics
        .iter()
        .any(|diagnostic| matches!(diagnostic.kind.as_str(), "fork" | "sequence-conflict"));
    match (has_fork, fork_policy) {
        (false, _) => "pass",
        (true, ChainForkPolicy::RejectUnexpectedForks) => "fail",
        (true, ChainForkPolicy::RetainForkEvidence) => "retained",
    }
}

/// The overall segment decision.
pub fn segment_decision(diagnostics: &[ChainDiagnostic], fork_policy: ChainForkPolicy) -> &'static str {
    if diagnostics.iter().any(|diagnostic| diagnostic_is_fatal(diagnostic, fork_policy)) {
        "fail"
    } else {
        "pass"
    }
}
