use molten_core::prolly_map::*;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeEngineError {
    Domain(Vec<MerkleError>),
    Port(StorageBoundaryError),
    Receipt(String),
    GenerationOverflow,
    GcAdmissionDenied,
    GcInventoryMismatch(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionAdmission {
    pub roots: Vec<PageRef>,
    pub pins: Vec<PageRef>,
    pub candidate_unreachable: Vec<PageRef>,
    pub generation_current: bool,
    pub retention_policy_allows: bool,
    pub deletion_authority_present: bool,
    /// The retention generation the admission was built against.
    pub retention_generation: u64,
}

pub type TreeEngineResult<T> = std::result::Result<T, TreeEngineError>;

/// A snapshot loaded from the block store, with the work the load performed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSnapshot {
    pub snapshot: IndexSnapshot,
    pub work: MerkleWorkCounters,
}

/// Load and validate a snapshot through one bounded read session.
///
/// The session holds at most one read transaction for the whole load. Child
/// discovery and validation share one operation-scoped decoded-node cache, so
/// every block is decoded once.
// r[impl molten.prolly_map.storage_boundary]
// r[impl molten.prolly_map.snapshot_profile_preflight]
// r[impl molten.prolly.readsession]
pub fn load_snapshot(
    port: &impl ProllyBlockStorePort,
    profile: &MerkleSpec,
    root: MerkleRoot,
) -> TreeEngineResult<LoadedSnapshot> {
    let profile_issues = validate_spec(profile);
    if !profile_issues.is_empty() {
        return Err(TreeEngineError::Domain(profile_issues));
    }
    let max_blocks = usize::try_from(profile.limits.max_graph_facts)
        .map_err(|_| TreeEngineError::Domain(vec![MerkleError::GraphLimitExceeded]))?;
    let bounds = ReadSessionBounds {
        max_blocks: profile.limits.max_graph_facts,
        max_bytes: u64::from(profile.limits.max_graph_facts).saturating_mul(u64::from(profile.max_node_bytes)),
    };
    let mut session = port.open_read_session(bounds).map_err(TreeEngineError::Port)?;
    let mut cache = DecodedNodeMemo::operation_scoped(profile.limits.max_graph_facts);
    let discovered = discover_blocks(session.as_mut(), profile, &root, max_blocks, &mut cache);
    let observation = session.close();
    let (blocks, discovery_decodes) = discovered?;
    let snapshot = IndexSnapshot { root, blocks };
    let read = validate_snapshot_cached(profile, &snapshot, &mut cache).map_err(TreeEngineError::Domain)?;
    let work = MerkleWorkCounters {
        nodes_read: observation.blocks_read,
        nodes_decoded: discovery_decodes.saturating_add(read.work.nodes_decoded),
        subtrees_not_traversed: 0,
        transactions_opened: observation.transactions_opened,
        bytes_copied: observation.bytes_copied,
    };
    debug_assert!(snapshot.blocks.len() <= max_blocks);
    debug_assert!(work.nodes_read <= profile.limits.max_graph_facts);
    Ok(LoadedSnapshot { snapshot, work })
}

fn discover_blocks(
    session: &mut dyn ProllyReadSession,
    profile: &MerkleSpec,
    root: &MerkleRoot,
    max_blocks: usize,
    cache: &mut DecodedNodeMemo,
) -> TreeEngineResult<(Vec<EncodedBlock>, u32)> {
    let mut pending = vec![root.top_node_ref.clone()];
    let mut seen = std::collections::BTreeSet::new();
    let mut blocks = Vec::new();
    let mut decodes = 0_u32;
    while let Some(node_ref) = pending.pop() {
        if !seen.insert(node_ref.clone()) {
            continue;
        }
        if blocks.len() >= max_blocks {
            return Err(TreeEngineError::Domain(vec![MerkleError::GraphLimitExceeded]));
        }
        let bytes = session
            .read_block(&node_ref)
            .map_err(TreeEngineError::Port)?
            .ok_or_else(|| missing_block_error(&node_ref))?;
        let block = EncodedBlock {
            node_ref: node_ref.clone(),
            bytes,
        };
        let (node, is_decoded) = decode_block_cached(profile, &block, cache).map_err(TreeEngineError::Domain)?;
        if is_decoded {
            decodes = decodes.saturating_add(1);
        }
        if let MerklePage::Internal(internal) = node {
            pending.extend(internal.children.into_iter().map(|child| child.node_ref));
        }
        blocks.push(block);
    }
    debug_assert!(blocks.len() <= max_blocks);
    debug_assert_eq!(blocks.len(), seen.len());
    Ok((blocks, decodes))
}

fn missing_block_error(node_ref: &PageRef) -> TreeEngineError {
    TreeEngineError::Domain(vec![MerkleError::MissingBlock(node_ref.as_str().to_string())])
}

pub fn publish_edit(
    port: &mut (impl ProllyBlockStorePort + ProllyRetentionPort),
    map_id: &str,
    expected: &ExpectedTreeRoot,
    plan: &EditPlan,
) -> TreeEngineResult<CanonicalPublicationReceipt> {
    validate_snapshot_from_plan(plan)?;
    if expected.root_ref.as_ref().is_some_and(|root_ref| root_ref != &plan.prior_root_ref) {
        return Err(TreeEngineError::Domain(vec![MerkleError::RootIdentityMismatch]));
    }
    // The staged blocks are pinned before they are staged, so a garbage
    // collection cannot delete content that an in-progress publication still
    // needs. The pin is released once the head carries the new root.
    let staged_block_refs = plan.staged_blocks.iter().map(|block| block.node_ref.clone()).collect::<Vec<_>>();
    port.pin_blocks(&staged_block_refs).map_err(TreeEngineError::Port)?;
    // A staging commit failure may already have become durable. Staged blocks
    // are content addressed, so re-staging them is idempotent: the staging
    // ambiguity stays separate from the head publication ambiguity.
    if let Err(error) = port.stage_blocks(&plan.staged_blocks) {
        if !error.outcome_unknown {
            return Err(TreeEngineError::Port(error));
        }
        port.stage_blocks(&plan.staged_blocks).map_err(TreeEngineError::Port)?;
    }
    let generation = expected.generation.checked_add(1).ok_or(TreeEngineError::GenerationOverflow)?;
    let next = PublishedTreeRoot {
        root: plan.next.snapshot.root.clone(),
        generation,
    };
    let observation = match port.compare_and_advance(map_id, expected, &next) {
        Ok(PublicationObservation::Unknown) => reconcile_publication(port, map_id, expected, &next)?,
        Ok(observation) => observation_status(observation),
        Err(error) if error.outcome_unknown => reconcile_publication(port, map_id, expected, &next)?,
        Err(error) => return Err(TreeEngineError::Port(error)),
    };
    let mut staged_block_refs = staged_block_refs;
    staged_block_refs.sort();
    // The pin is released once the publication reached a terminal outcome. An
    // unknown outcome keeps the pin: the head may still carry the staged
    // blocks, and a garbage collection must not delete them.
    if !matches!(observation, PublicationStatus::Unknown) {
        port.release_pins(&staged_block_refs).map_err(TreeEngineError::Port)?;
    }
    let receipt = PublicationReceipt {
        schema: PROLLY_PUBLICATION_RECEIPT_SCHEMA.to_string(),
        map_id: map_id.to_string(),
        prior_root_ref: expected.root_ref.clone(),
        next_root_ref: next.root.root_ref,
        generation,
        staged_block_refs,
        status: observation,
        authorizes_future_mutation: false,
        deletion_authorized: false,
        non_claims: receipt_non_claims(),
    };
    debug_assert_eq!(receipt.generation, expected.generation.saturating_add(1));
    debug_assert!(!receipt.authorizes_future_mutation);
    canonical_publication_receipt(&receipt).map_err(|error| TreeEngineError::Receipt(error.to_string()))
}

pub fn execute_gc(
    port: &mut (impl ProllyBlockStorePort + ProllyRetentionPort),
    plan: &GcPlan,
    admission: &DeletionAdmission,
) -> TreeEngineResult<()> {
    let mut roots = admission.roots.clone();
    roots.sort();
    roots.dedup();
    let mut pins = admission.pins.clone();
    pins.sort();
    pins.dedup();
    let mut candidates = admission.candidate_unreachable.clone();
    candidates.sort();
    candidates.dedup();
    let is_plan_ready = plan.complete && !plan.deletion_authorized;
    let is_inventory_matched = roots == plan.roots && pins == plan.pins && candidates == plan.candidate_unreachable;
    let is_admission_valid =
        admission.generation_current && admission.retention_policy_allows && admission.deletion_authority_present;
    if !is_plan_ready || !is_inventory_matched || !is_admission_valid {
        return Err(TreeEngineError::GcAdmissionDenied);
    }
    debug_assert!(plan.complete);
    debug_assert_eq!(roots, plan.roots);
    let expected = RetentionInventory {
        roots,
        pins,
        retention_generation: admission.retention_generation,
    };
    let outcome = port
        .compare_retention_inventory_and_delete(&expected, &plan.candidate_unreachable)
        .map_err(TreeEngineError::Port)?;
    match outcome {
        GcDeletionOutcome::Deleted { .. } => Ok(()),
        GcDeletionOutcome::InventoryMismatch { reason } => Err(TreeEngineError::GcInventoryMismatch(reason)),
    }
}

fn validate_snapshot_from_plan(plan: &EditPlan) -> TreeEngineResult<()> {
    let is_profile_mismatch = plan.next.snapshot.root.profile_ref != plan.profile_ref;
    let is_unchanged_root_with_edits = plan.next.snapshot.root.root_ref == plan.prior_root_ref
        && plan.edit_count > 0
        && !plan.staged_blocks.is_empty();
    if is_profile_mismatch || is_unchanged_root_with_edits {
        return Err(TreeEngineError::Domain(vec![MerkleError::RootProfileMismatch]));
    }
    Ok(())
}

// r[impl molten.prolly.publication.reconcile]
/// Resolve an unknown publication outcome by reading the durable store back.
///
/// The exact successor root resolves to applied, the exact predecessor root
/// resolves to not applied, and a conflicting, corrupt, or unavailable readback
/// stays unknown: it is never reported as applied or not applied.
fn reconcile_publication(
    port: &impl ProllyBlockStorePort,
    map_id: &str,
    expected: &ExpectedTreeRoot,
    next: &PublishedTreeRoot,
) -> TreeEngineResult<PublicationStatus> {
    let Ok(observed) = port.read_root(map_id) else {
        return Ok(PublicationStatus::Unknown);
    };
    if observed.as_ref() == Some(next) {
        return Ok(PublicationStatus::AppliedAfterReconciliation);
    }
    if expected_matches(expected, observed.as_ref()) {
        return Ok(PublicationStatus::NotAppliedAfterReconciliation);
    }
    Ok(PublicationStatus::Unknown)
}

fn expected_matches(expected: &ExpectedTreeRoot, observed: Option<&PublishedTreeRoot>) -> bool {
    match (expected.root_ref.as_ref(), observed) {
        (None, None) => expected.generation == 0,
        (Some(root_ref), Some(observed)) => {
            root_ref == &observed.root.root_ref && expected.generation == observed.generation
        }
        _ => false,
    }
}

const fn observation_status(observation: PublicationObservation) -> PublicationStatus {
    match observation {
        PublicationObservation::Applied => PublicationStatus::Applied,
        PublicationObservation::AlreadyApplied => PublicationStatus::AlreadyApplied,
        PublicationObservation::Stale => PublicationStatus::Stale,
        PublicationObservation::Unknown => PublicationStatus::Unknown,
    }
}
