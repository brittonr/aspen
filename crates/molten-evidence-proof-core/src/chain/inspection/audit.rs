//! Chain indexing and segment verification over a [`ChainArtifactStore`].

use super::traversal::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Indexes every chain artifact in `store`. Every other listed artifact is probed rather than read:
/// a failure still refuses the index, but the artifact's value is never built.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn build_chain_index<S: ChainArtifactStore>(store: &S) -> ChainResult<ChainIndex, S> {
    let mut index = ChainIndex::default();
    let mut entry_count = 0usize;
    for entry in store.list().map_err(ChainError::Store)? {
        entry_count = entry_count.saturating_add(1);
        let entry_ref = entry.artifact_ref.as_str();
        match entry.artifact_kind.as_str() {
            "chain-link" => index.insert_link(entry_ref, parse_chain_link(&read(store, entry_ref)?)?)?,
            "chain-predicate-receipt" => {
                let receipt = parse_chain_predicate_receipt(&read(store, entry_ref)?)?;
                index.insert_predicate_receipt(entry_ref, receipt)?;
            }
            "chain-fork-evidence" => {
                index.insert_fork_evidence(entry_ref, parse_chain_fork_record(&read(store, entry_ref)?)?)?;
            }
            "chain-anchor" => index.insert_anchor(entry_ref, parse_chain_anchor(&read(store, entry_ref)?)?)?,
            "chain-checkpoint" => {
                index.insert_checkpoint(entry_ref, parse_chain_checkpoint(&read(store, entry_ref)?)?)?;
            }
            _ => probe(store, entry_ref)?,
        }
    }
    index.finish_heads()?;
    debug_assert!(index.links_by_ref.len() <= entry_count);
    debug_assert!(index.links_by_ref.len() <= MAX_EVIDENCE_CHAIN_LINKS);
    Ok(index)
}

/// Verifies the segment of `chain` from `anchor_ref` (or genesis) to `expected_head` (or the
/// single current head), rejecting unexpected forks.
pub fn verify_chain_segment<S: ChainArtifactStore>(
    store: &mut S,
    chain: &ChainScope,
    anchor_ref: Option<&str>,
    expected_head: Option<&str>,
) -> ChainResult<ChainVerify, S> {
    verify_chain_segment_with_policy(store, chain, anchor_ref, expected_head, ChainForkPolicy::RejectUnexpectedForks)
}

/// Verifies a segment under `fork_policy`, storing its fork evidence, predicate receipts and verify
/// receipt.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn verify_chain_segment_with_policy<S: ChainArtifactStore>(
    store: &mut S,
    chain: &ChainScope,
    anchor_ref: Option<&str>,
    expected_head: Option<&str>,
    fork_policy: ChainForkPolicy,
) -> ChainResult<ChainVerify, S> {
    let index = build_chain_index(store)?;
    let segment = Segment {
        index: &index,
        chain,
        anchor_ref,
    };
    let discovered_heads = index.heads_for_chain(chain);
    let walked = inspect_segment(store, segment, expected_head, &discovered_heads, fork_policy)?;
    let decision = diagnose::segment_decision(&walked.diagnostics, fork_policy);
    let predicate_receipt_refs =
        admission::verdicts::store_segment_predicate_receipts(store, &admission::verdicts::SegmentPredicates {
            decision,
            chain,
            anchor_ref,
            expected_head,
            discovered_heads: &discovered_heads,
            verified_links: &walked.verified_links,
            payload_refs: &walked.payload_refs,
            diagnostics: &walked.diagnostics,
            fork_policy,
        })?;
    let receipt_value = chain_verify_receipt_value_with_policy(&ChainVerifyReceiptPolicyValueInput {
        receipt: ChainVerifyReceiptValueInput {
            decision,
            chain,
            anchor_ref,
            expected_head,
            discovered_heads: &discovered_heads,
            verified_links: &walked.verified_links,
            payload_refs: &walked.payload_refs,
            diagnostics: &walked.diagnostics,
        },
        predicate_receipt_refs: &predicate_receipt_refs,
        fork_policy,
    });
    let receipt_ref = molten_preserves_core::build::canonical_hash(&receipt_value);
    import_expecting(store, &receipt_value, ExpectedImport {
        expected_ref: &receipt_ref,
        what: "chain verify receipt",
    })?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(predicate_receipt_refs.len() >= 2);
    Ok(ChainVerify {
        decision: decision.to_owned(),
        chain: chain.clone(),
        anchor_ref: anchor_ref.map(ToOwned::to_owned),
        expected_head: expected_head.map(ToOwned::to_owned),
        discovered_heads,
        verified_links: walked.verified_links,
        payload_refs: walked.payload_refs,
        diagnostics: walked.diagnostics,
        predicate_receipt_refs,
        receipt_ref,
        receipt_value,
    })
}

/// Records, in order, a missing chain, the anchor and head diagnostics, the forks (storing their
/// evidence), and the backward walk from the selected head.
fn inspect_segment<S: ChainArtifactStore>(
    store: &mut S,
    segment: Segment<'_>,
    expected_head: Option<&str>,
    discovered_heads: &[String],
    fork_policy: ChainForkPolicy,
) -> ChainResult<Walked, S> {
    let (index, chain) = (segment.index, segment.chain);
    let chain_refs = index.links_for_chain(chain);
    let mut diagnostics = Vec::new();
    if chain_refs.is_empty() {
        diagnostics.push(ChainDiagnostic::new("missing-chain", "no links found for requested chain", Vec::new()));
    }
    diagnostics.extend(diagnose::anchor_diagnostic(index, chain, segment.anchor_ref));
    let (selected_head, head_diagnostic) =
        diagnose::select_head_for_verification(expected_head, discovered_heads, index, chain);
    diagnostics.extend(head_diagnostic);
    let forks = ForkScan {
        chain_refs: &chain_refs,
        discovered_heads,
        selected_head: selected_head.as_deref(),
        fork_policy,
    };
    diagnostics.extend(detect_forks(store, segment, &forks)?);
    let walked = match selected_head.as_deref() {
        Some(head_ref) => walk_links(store, segment, head_ref)?,
        None => Walked::default(),
    };
    diagnostics.extend(walked.diagnostics);
    debug_assert!(walked.verified_links.len() <= chain_refs.len());
    debug_assert!(walked.payload_refs.len() <= walked.verified_links.len());
    Ok(Walked {
        verified_links: walked.verified_links,
        payload_refs: walked.payload_refs,
        diagnostics,
    })
}

struct ForkScan<'a> {
    chain_refs: &'a [String],
    discovered_heads: &'a [String],
    selected_head: Option<&'a str>,
    fork_policy: ChainForkPolicy,
}

/// A detected fork: its parent (if any), the competing refs, its diagnostic kind and detail.
type ForkFinding<'a> = (Option<&'a str>, Vec<String>, &'static str, String);

/// Records multi-head, multi-child and sequence-conflict forks, storing fork evidence for each.
fn detect_forks<S: ChainArtifactStore>(
    store: &mut S,
    segment: Segment<'_>,
    scan: &ForkScan<'_>,
) -> ChainResult<Vec<ChainDiagnostic>, S> {
    fork_findings(segment, scan)
        .into_iter()
        .map(|(parent_ref, mut refs, kind, detail)| -> ChainResult<ChainDiagnostic, S> {
            let evidence_ref = admission::verdicts::store_chain_fork_record(store, &ChainForkRecordValueInput {
                chain: segment.chain,
                parent_ref,
                child_refs: &refs,
                selected_head: scan.selected_head,
                fork_policy: scan.fork_policy,
            })?;
            refs.push(evidence_ref);
            Ok(ChainDiagnostic::new(kind, detail, refs))
        })
        .collect()
}

/// The multi-head fork, then each multi-child parent, then each sequence conflict, in that order.
fn fork_findings<'a>(segment: Segment<'_>, scan: &ForkScan<'a>) -> Vec<ForkFinding<'a>> {
    let (index, chain) = (segment.index, segment.chain);
    let head_fork = (scan.discovered_heads.len() > 1)
        .then(|| (None, scan.discovered_heads.to_vec(), "fork", "chain has more than one derived head".to_owned()));
    let parent_forks = scan.chain_refs.iter().filter_map(|link_ref| {
        let children = index
            .children_for_parent(link_ref)
            .into_iter()
            .filter(|child_ref| index.links_by_ref.get(child_ref).is_some_and(|child| &child.chain == chain))
            .collect::<Vec<_>>();
        (children.len() > 1).then(|| {
            let detail = "chain parent has multiple children under fork verification policy".to_owned();
            (Some(link_ref.as_str()), children, "fork", detail)
        })
    });
    let sequence_conflicts = index
        .links_by_sequence
        .iter()
        .filter(|((entry_chain, _), occupants)| entry_chain == chain && occupants.len() > 1)
        .map(|((_, sequence), occupants)| {
            let detail = format!("chain sequence {sequence} has multiple links");
            (None, occupants.iter().cloned().collect(), "sequence-conflict", detail)
        });
    let findings: Vec<ForkFinding<'a>> = head_fork.into_iter().chain(parent_forks).chain(sequence_conflicts).collect();
    if scan.discovered_heads.len() > 1 {
        debug_assert!(!findings.is_empty());
    }
    debug_assert!(findings.iter().all(|(_, refs, _, _)| refs.len() >= 2));
    findings
}
