//! The backward walk of a chain segment from its head to the anchor or genesis.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The chain being verified and the requested segment endpoints.
#[derive(Clone, Copy)]
pub(super) struct Segment<'a> {
    pub(super) index: &'a ChainIndex,
    pub(super) chain: &'a ChainScope,
    pub(super) anchor_ref: Option<&'a str>,
}

/// A walked segment: its verified links in chain order, the available payload refs, and the
/// diagnostics the walk recorded.
#[derive(Default)]
pub(super) struct Walked {
    pub(super) verified_links: Vec<String>,
    pub(super) payload_refs: Vec<String>,
    pub(super) diagnostics: Vec<ChainDiagnostic>,
}

#[derive(Default)]
struct WalkState {
    reverse_segment: Vec<String>,
    payload_refs: alloc::collections::BTreeSet<String>,
    seen_refs: alloc::collections::BTreeSet<String>,
    diagnostics: Vec<ChainDiagnostic>,
}

/// Walks back from `head_ref` to the anchor or genesis.
pub(super) fn walk_links<S: ChainArtifactStore>(
    store: &S,
    segment: Segment<'_>,
    head_ref: &str,
) -> ChainResult<Walked, S> {
    let link_count = segment.index.links_by_ref.len();
    molten_preserves_core::bounded::ensure_count_at_most(link_count, MAX_EVIDENCE_CHAIN_LINKS, "evidence chain links")
        .map_err(KernelError::from)?;
    let mut state = WalkState::default();
    let mut current_ref = head_ref.to_owned();
    for _ in 0..=link_count {
        let (next_state, next_ref) = walk_next(store, segment, &current_ref, state)?;
        state = next_state;
        let Some(previous_ref) = next_ref else {
            break;
        };
        current_ref = previous_ref;
    }
    if state.reverse_segment.len() > link_count {
        state.diagnostics.push(ChainDiagnostic::new(
            "chain-bound",
            "chain segment traversal exceeded available link count",
            vec![head_ref.to_owned()],
        ));
    }
    let verified_links = state.reverse_segment.into_iter().rev().collect::<Vec<_>>();
    let mut diagnostics = state.diagnostics;
    diagnostics.extend(diagnose::validate_verified_segment(segment.index, segment.anchor_ref, &verified_links));
    debug_assert!(link_count <= MAX_EVIDENCE_CHAIN_LINKS);
    debug_assert!(verified_links.len() <= MAX_EVIDENCE_CHAIN_LINKS);
    Ok(Walked {
        verified_links,
        payload_refs: state.payload_refs.into_iter().collect(),
        diagnostics,
    })
}

fn walk_next<S: ChainArtifactStore>(
    store: &S,
    segment: Segment<'_>,
    current_ref: &str,
    mut state: WalkState,
) -> ChainResult<(WalkState, Option<String>), S> {
    let refs = vec![current_ref.to_owned()];
    if !state.seen_refs.insert(current_ref.to_owned()) {
        state
            .diagnostics
            .push(ChainDiagnostic::new("cycle", "chain segment contains a repeated link ref", refs));
        return Ok((state, None));
    }
    let Some(link) = segment.index.links_by_ref.get(current_ref) else {
        state.diagnostics.push(ChainDiagnostic::new(
            "missing-link",
            "chain segment names an unavailable previous link",
            refs,
        ));
        return Ok((state, None));
    };
    if &link.chain != segment.chain {
        state.diagnostics.push(ChainDiagnostic::new(
            "link-chain-mismatch",
            "chain segment crossed into a different scope/id/epoch",
            vec![link.link_ref.clone()],
        ));
        return Ok((state, None));
    }
    state = note_payload(store, link, state);
    molten_preserves_core::bounded::push(
        &mut state.reverse_segment,
        link.link_ref.clone(),
        MAX_EVIDENCE_CHAIN_LINKS,
        "evidence chain verified links",
    )
    .map_err(KernelError::from)?;
    debug_assert_eq!(&link.chain, segment.chain);
    debug_assert!(state.reverse_segment.len() <= MAX_EVIDENCE_CHAIN_LINKS);
    if segment.anchor_ref == Some(link.link_ref.as_str()) {
        return Ok((state, None));
    }
    if let Some(previous_ref) = &link.previous_link_ref {
        return Ok((state, Some(previous_ref.clone())));
    }
    if let Some(anchor_ref) = segment.anchor_ref {
        state.diagnostics.push(ChainDiagnostic::new(
            "anchor-descent",
            "head does not descend from requested anchor",
            vec![anchor_ref.to_owned(), link.link_ref.clone()],
        ));
    }
    Ok((state, None))
}

/// A payload probe failure is a `missing-payload` diagnostic, not a store failure: the ledger read
/// API does not distinguish not-found from I/O, and verification fails closed on either.
fn note_payload<S: ChainArtifactStore>(store: &S, link: &ChainLink, mut state: WalkState) -> WalkState {
    match store.probe(&link.payload.artifact_ref) {
        Ok(()) => {
            state.payload_refs.insert(link.payload.artifact_ref.clone());
        }
        Err(error) => state.diagnostics.push(ChainDiagnostic::new(
            "missing-payload",
            format!("payload ref is unavailable in the ledger: {error}"),
            vec![link.payload.artifact_ref.clone(), link.link_ref.clone()],
        )),
    }
    state
}
