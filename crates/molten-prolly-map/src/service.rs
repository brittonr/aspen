use molten_core::prolly_map::*;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProllyServiceError {
    Domain(Vec<ProllyIssue>),
    Port(ProllyPortError),
    Receipt(String),
    GenerationOverflow,
    GcAdmissionDenied,
    GcInventoryMismatch(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProllyDeletionAdmission {
    pub roots: Vec<NodeRef>,
    pub pins: Vec<NodeRef>,
    pub candidate_unreachable: Vec<NodeRef>,
    pub generation_current: bool,
    pub retention_policy_allows: bool,
    pub deletion_authority_present: bool,
    /// The retention generation the admission was built against.
    pub retention_generation: u64,
}

pub type ProllyServiceResult<T> = std::result::Result<T, ProllyServiceError>;

/// A snapshot loaded from the block store, with the work the load performed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedProllySnapshot {
    pub snapshot: MapSnapshot,
    pub work: ProllyWorkCounters,
}

/// Load and validate a snapshot through one bounded read session.
///
/// The session holds at most one read transaction for the whole load. Child
/// discovery and validation share one operation-scoped decoded-node cache, so
/// every block is decoded once.
// r[impl molten.prolly_map.storage_boundary]
// r[impl molten.prolly_map.snapshot_profile_preflight]
// r[impl molten.prolly.readsession]
pub fn load_prolly_snapshot(
    port: &impl ProllyBlockStorePort,
    profile: &ProllyProfile,
    root: ProllyRoot,
) -> ProllyServiceResult<LoadedProllySnapshot> {
    let profile_issues = validate_profile(profile);
    if !profile_issues.is_empty() {
        return Err(ProllyServiceError::Domain(profile_issues));
    }
    let max_blocks = usize::try_from(profile.limits.max_graph_facts)
        .map_err(|_| ProllyServiceError::Domain(vec![ProllyIssue::GraphLimitExceeded]))?;
    let bounds = ReadSessionBounds {
        max_blocks: profile.limits.max_graph_facts,
        max_bytes: u64::from(profile.limits.max_graph_facts).saturating_mul(u64::from(profile.max_node_bytes)),
    };
    let mut session = port.open_read_session(bounds).map_err(ProllyServiceError::Port)?;
    let mut cache = DecodedNodeCache::operation_scoped(profile.limits.max_graph_facts);
    let discovered = discover_blocks(session.as_mut(), profile, &root, max_blocks, &mut cache);
    let observation = session.close();
    let (blocks, discovery_decodes) = discovered?;
    let snapshot = MapSnapshot { root, blocks };
    let read = validate_snapshot_cached(profile, &snapshot, &mut cache).map_err(ProllyServiceError::Domain)?;
    let work = ProllyWorkCounters {
        nodes_read: observation.blocks_read,
        nodes_decoded: discovery_decodes.saturating_add(read.work.nodes_decoded),
        subtrees_not_traversed: 0,
        transactions_opened: observation.transactions_opened,
        bytes_copied: observation.bytes_copied,
    };
    Ok(LoadedProllySnapshot { snapshot, work })
}

fn discover_blocks(
    session: &mut dyn ProllyReadSession,
    profile: &ProllyProfile,
    root: &ProllyRoot,
    max_blocks: usize,
    cache: &mut DecodedNodeCache,
) -> ProllyServiceResult<(Vec<EncodedBlock>, u32)> {
    let mut pending = vec![root.top_node_ref.clone()];
    let mut seen = std::collections::BTreeSet::new();
    let mut blocks = Vec::new();
    let mut decodes = 0_u32;
    while let Some(node_ref) = pending.pop() {
        if !seen.insert(node_ref.clone()) {
            continue;
        }
        if blocks.len() >= max_blocks {
            return Err(ProllyServiceError::Domain(vec![ProllyIssue::GraphLimitExceeded]));
        }
        let bytes = session
            .read_block(&node_ref)
            .map_err(ProllyServiceError::Port)?
            .ok_or_else(|| missing_block_error(&node_ref))?;
        let block = EncodedBlock {
            node_ref: node_ref.clone(),
            bytes,
        };
        let (node, is_decoded) = decode_block_cached(profile, &block, cache).map_err(ProllyServiceError::Domain)?;
        if is_decoded {
            decodes = decodes.saturating_add(1);
        }
        if let ProllyNode::Internal(internal) = node {
            pending.extend(internal.children.into_iter().map(|child| child.node_ref));
        }
        blocks.push(block);
    }
    Ok((blocks, decodes))
}

fn missing_block_error(node_ref: &NodeRef) -> ProllyServiceError {
    ProllyServiceError::Domain(vec![ProllyIssue::MissingBlock(node_ref.as_str().to_string())])
}

pub fn publish_prolly_edit(
    port: &mut (impl ProllyBlockStorePort + ProllyRetentionPort),
    map_id: &str,
    expected: &ExpectedProllyRoot,
    plan: &EditPlan,
) -> ProllyServiceResult<CanonicalProllyPublicationReceipt> {
    validate_snapshot_from_plan(plan)?;
    if expected.root_ref.as_ref().is_some_and(|root_ref| root_ref != &plan.prior_root_ref) {
        return Err(ProllyServiceError::Domain(vec![ProllyIssue::RootIdentityMismatch]));
    }
    // The staged blocks are pinned before they are staged, so a garbage
    // collection cannot delete content that an in-progress publication still
    // needs. The pin is released once the head carries the new root.
    let staged_block_refs = plan.staged_blocks.iter().map(|block| block.node_ref.clone()).collect::<Vec<_>>();
    port.pin_blocks(&staged_block_refs).map_err(ProllyServiceError::Port)?;
    // A staging commit failure may already have become durable. Staged blocks
    // are content addressed, so re-staging them is idempotent: the staging
    // ambiguity stays separate from the head publication ambiguity.
    if let Err(error) = port.stage_blocks(&plan.staged_blocks) {
        if !error.outcome_unknown {
            return Err(ProllyServiceError::Port(error));
        }
        port.stage_blocks(&plan.staged_blocks).map_err(ProllyServiceError::Port)?;
    }
    let generation = expected.generation.checked_add(1).ok_or(ProllyServiceError::GenerationOverflow)?;
    let next = PublishedProllyRoot {
        root: plan.next.snapshot.root.clone(),
        generation,
    };
    let observation = match port.compare_and_advance(map_id, expected, &next) {
        Ok(ProllyPublicationObservation::Unknown) => reconcile_publication(port, map_id, expected, &next)?,
        Ok(observation) => observation_status(observation),
        Err(error) if error.outcome_unknown => reconcile_publication(port, map_id, expected, &next)?,
        Err(error) => return Err(ProllyServiceError::Port(error)),
    };
    let mut staged_block_refs = staged_block_refs;
    staged_block_refs.sort();
    // The pin is released once the publication reached a terminal outcome. An
    // unknown outcome keeps the pin: the head may still carry the staged
    // blocks, and a garbage collection must not delete them.
    if !matches!(observation, ProllyPublicationStatus::Unknown) {
        port.release_pins(&staged_block_refs).map_err(ProllyServiceError::Port)?;
    }
    let receipt = ProllyPublicationReceipt {
        schema: PROLLY_PUBLICATION_RECEIPT_SCHEMA.to_string(),
        map_id: map_id.to_string(),
        prior_root_ref: expected.root_ref.clone(),
        next_root_ref: next.root.root_ref,
        generation,
        staged_block_refs,
        status: observation,
        authorizes_future_mutation: false,
        deletion_authorized: false,
        non_claims: prolly_receipt_non_claims(),
    };
    canonical_prolly_publication_receipt(&receipt).map_err(|error| ProllyServiceError::Receipt(error.to_string()))
}

pub fn execute_prolly_gc(
    port: &mut (impl ProllyBlockStorePort + ProllyRetentionPort),
    plan: &GcPlan,
    admission: &ProllyDeletionAdmission,
) -> ProllyServiceResult<()> {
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
        return Err(ProllyServiceError::GcAdmissionDenied);
    }
    let expected = ProllyRetentionInventory {
        roots,
        pins,
        retention_generation: admission.retention_generation,
    };
    let outcome = port
        .compare_retention_inventory_and_delete(&expected, &plan.candidate_unreachable)
        .map_err(ProllyServiceError::Port)?;
    match outcome {
        GcDeletionOutcome::Deleted { .. } => Ok(()),
        GcDeletionOutcome::InventoryMismatch { reason } => Err(ProllyServiceError::GcInventoryMismatch(reason)),
    }
}

fn validate_snapshot_from_plan(plan: &EditPlan) -> ProllyServiceResult<()> {
    let is_profile_mismatch = plan.next.snapshot.root.profile_ref != plan.profile_ref;
    let is_unchanged_root_with_edits = plan.next.snapshot.root.root_ref == plan.prior_root_ref
        && plan.edit_count > 0
        && !plan.staged_blocks.is_empty();
    if is_profile_mismatch || is_unchanged_root_with_edits {
        return Err(ProllyServiceError::Domain(vec![ProllyIssue::RootProfileMismatch]));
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
    expected: &ExpectedProllyRoot,
    next: &PublishedProllyRoot,
) -> ProllyServiceResult<ProllyPublicationStatus> {
    let Ok(observed) = port.read_root(map_id) else {
        return Ok(ProllyPublicationStatus::Unknown);
    };
    if observed.as_ref() == Some(next) {
        return Ok(ProllyPublicationStatus::AppliedAfterReconciliation);
    }
    if expected_matches(expected, observed.as_ref()) {
        return Ok(ProllyPublicationStatus::NotAppliedAfterReconciliation);
    }
    Ok(ProllyPublicationStatus::Unknown)
}

fn expected_matches(expected: &ExpectedProllyRoot, observed: Option<&PublishedProllyRoot>) -> bool {
    match (expected.root_ref.as_ref(), observed) {
        (None, None) => expected.generation == 0,
        (Some(root_ref), Some(observed)) => {
            root_ref == &observed.root.root_ref && expected.generation == observed.generation
        }
        _ => false,
    }
}

const fn observation_status(observation: ProllyPublicationObservation) -> ProllyPublicationStatus {
    match observation {
        ProllyPublicationObservation::Applied => ProllyPublicationStatus::Applied,
        ProllyPublicationObservation::AlreadyApplied => ProllyPublicationStatus::AlreadyApplied,
        ProllyPublicationObservation::Stale => ProllyPublicationStatus::Stale,
        ProllyPublicationObservation::Unknown => ProllyPublicationStatus::Unknown,
    }
}
