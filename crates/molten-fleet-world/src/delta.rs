//! O(log N) Merkle diff sync (`compute_world_delta` / `apply_verified_world_delta`)
//! with mandatory contiguous `FleetWorldHead` chain verification and strict Ed25519
//! witness quorum verification over `molten_core::prolly_map`.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use ed25519_dalek::SigningKey;
use ed25519_dalek::VerifyingKey;
use molten_core::prolly_map::DiffKind;
use molten_core::prolly_map::DiffRecord;
use molten_core::prolly_map::EncodedBlock;
use molten_core::prolly_map::MapSnapshot;
use molten_core::prolly_map::NodeRef;
use molten_core::prolly_map::ProfileRef;
use molten_core::prolly_map::ProllyNode;
use molten_core::prolly_map::ProllyProfile;
use molten_core::prolly_map::ProllyRoot;
use molten_core::prolly_map::RootRef;
use molten_core::prolly_map::decode_block;
use molten_core::prolly_map::diff_maps;
use serde::Deserialize;
use serde::Serialize;

use crate::digest::DigestRef;
use crate::digest::WitnessSignature;
use crate::digest::domain_hasher;
use crate::digest::finish_digest;
use crate::digest::hash_bytes;
use crate::digest::hash_str;
use crate::error::FleetWorldError;
use crate::world::FleetWorldHead;
use crate::world::FleetWorldState;

/// Domain separation tag for canonical delta witness digests.
pub const FLEET_DELTA_WITNESS_DOMAIN: &str = "onixresearch.molten.fleet-world.delta-witness.v1";
/// Domain separation tag for Ed25519 witness signatures over delta witness digests.
pub const FLEET_DELTA_WITNESS_SIG_DOMAIN: &str = "onixresearch.molten.fleet-world.delta-sig.v1";
/// Maximum number of intermediate epoch heads carried in a single multi-epoch catch-up delta.
pub const MAX_DELTA_INTERMEDIATE_HEADS: usize = 4_096;

/// Serializable wire representation of a Prolly-Tree `ProllyRoot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireProllyRoot {
    pub schema: String,
    pub profile_ref: String,
    pub top_node_ref: String,
    pub height: u16,
    pub entry_count: u32,
    pub root_ref: String,
}

impl From<&ProllyRoot> for WireProllyRoot {
    fn from(root: &ProllyRoot) -> Self {
        Self {
            schema: root.schema.clone(),
            profile_ref: root.profile_ref.as_str().to_string(),
            top_node_ref: root.top_node_ref.as_str().to_string(),
            height: root.height,
            entry_count: root.entry_count,
            root_ref: root.root_ref.as_str().to_string(),
        }
    }
}

impl WireProllyRoot {
    /// Convert back to `molten_core::prolly_map::ProllyRoot`.
    pub fn to_prolly_root(&self) -> ProllyRoot {
        ProllyRoot {
            schema: self.schema.clone(),
            profile_ref: ProfileRef::new(self.profile_ref.clone()),
            top_node_ref: NodeRef::new(self.top_node_ref.clone()),
            height: self.height,
            entry_count: self.entry_count,
            root_ref: RootRef::new(self.root_ref.clone()),
        }
    }
}

/// Serializable wire representation of a content-addressed Prolly-Tree `EncodedBlock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireEncodedBlock {
    pub node_ref: String,
    pub bytes: Vec<u8>,
}

impl From<&EncodedBlock> for WireEncodedBlock {
    fn from(block: &EncodedBlock) -> Self {
        Self {
            node_ref: block.node_ref.as_str().to_string(),
            bytes: block.bytes.clone(),
        }
    }
}

impl WireEncodedBlock {
    /// Convert back to `molten_core::prolly_map::EncodedBlock`.
    pub fn to_encoded_block(&self) -> EncodedBlock {
        EncodedBlock {
            node_ref: NodeRef::new(self.node_ref.clone()),
            bytes: self.bytes.clone(),
        }
    }
}

/// Kind of semantic entry change in a verified fleet world delta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FleetDiffKind {
    Added,
    Removed,
    Modified,
}

impl FleetDiffKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Modified => "modified",
        }
    }
}

impl From<DiffKind> for FleetDiffKind {
    fn from(kind: DiffKind) -> Self {
        match kind {
            DiffKind::Added => Self::Added,
            DiffKind::Removed => Self::Removed,
            DiffKind::Modified => Self::Modified,
        }
    }
}

/// One semantic key-value delta record derived from `molten_core::prolly_map::diff_maps`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetDiffRecord {
    pub kind: FleetDiffKind,
    pub key: Vec<u8>,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

impl From<&DiffRecord> for FleetDiffRecord {
    fn from(record: &DiffRecord) -> Self {
        Self {
            kind: record.kind.into(),
            key: record.key.clone(),
            before: record.before.clone(),
            after: record.after.clone(),
        }
    }
}

/// Cryptographic witness binding a [`FleetWorldDelta`] to its base/intermediate/target heads,
/// diff records, missing Prolly blocks, and strict Ed25519 witness quorum signatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeltaWitness {
    pub shared_node_count: u32,
    pub subtrees_not_traversed: u32,
    pub missing_block_count: u32,
    pub witness_digest: DigestRef,
    pub signatures: Vec<WitnessSignature>,
}

/// Mandatory Ed25519 quorum policy for verifying witness signatures on deltas, promotions,
/// generation blessings, and witnessed replay events.
#[derive(Debug, Clone)]
pub struct WitnessQuorumPolicy {
    pub trusted_keys: BTreeMap<String, VerifyingKey>,
    pub min_quorum: usize,
}

impl WitnessQuorumPolicy {
    /// Construct a fail-closed quorum policy (`min_quorum >= 1`, `min_quorum <=
    /// trusted_keys.len()`).
    pub fn new(trusted_keys: BTreeMap<String, VerifyingKey>, min_quorum: usize) -> Result<Self, FleetWorldError> {
        if min_quorum == 0 || min_quorum > trusted_keys.len() {
            return Err(FleetWorldError::WitnessVerificationFailed(format!(
                "invalid witness quorum {min_quorum} for {} trusted keys",
                trusted_keys.len()
            )));
        }
        for (id, key) in &trusted_keys {
            if id.is_empty() || key.is_weak() {
                return Err(FleetWorldError::WitnessVerificationFailed(format!(
                    "invalid or weak trusted witness key for `{id}`"
                )));
            }
        }
        Ok(Self {
            trusted_keys,
            min_quorum,
        })
    }
}

/// Verify that `signatures` contains at least `policy.min_quorum` distinct trusted signers whose
/// strict Ed25519 signatures verify over `(domain, digest)`.
pub fn verify_witness_quorum(
    domain: &str,
    digest: &DigestRef,
    signatures: &[WitnessSignature],
    policy: &WitnessQuorumPolicy,
) -> Result<(), FleetWorldError> {
    let mut verified_signers = BTreeSet::new();
    for sig in signatures {
        let Some(verifying_key) = policy.trusted_keys.get(&sig.signer_id) else {
            return Err(FleetWorldError::WitnessVerificationFailed(format!(
                "untrusted witness signer `{}`",
                sig.signer_id
            )));
        };
        if !verified_signers.insert(sig.signer_id.clone()) {
            return Err(FleetWorldError::WitnessVerificationFailed(format!(
                "duplicate witness signature from `{}`",
                sig.signer_id
            )));
        }
        sig.verify_strict(domain, verifying_key, digest)?;
    }
    if verified_signers.len() < policy.min_quorum {
        return Err(FleetWorldError::WitnessVerificationFailed(format!(
            "insufficient witness quorum: verified {}, required {}",
            verified_signers.len(),
            policy.min_quorum
        )));
    }
    Ok(())
}

/// O(log N) Merkle diff package enabling a lagging or rejoining host to catch up from `base_head`
/// to `target_head` in a single cryptographically verified diff, carrying the complete contiguous
/// `intermediate_heads` chain (`base.epoch + 1 .. target.epoch`) so multi-epoch catch-up never
/// skips hash-chain ancestry verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetWorldDelta {
    pub base_head: FleetWorldHead,
    pub intermediate_heads: Vec<FleetWorldHead>,
    pub target_head: FleetWorldHead,
    pub target_root: WireProllyRoot,
    pub diff_records: Vec<FleetDiffRecord>,
    pub missing_blocks: Vec<WireEncodedBlock>,
    pub witness: DeltaWitness,
}

/// Compute an O(log N) Merkle diff delta from `base` to `target` using
/// `molten_core::prolly_map::diff_maps`, verifying the full contiguous `intermediate_heads`
/// ancestry chain (`base.epoch + 1 .. target.epoch`) and signing `DeltaWitness` with `signers`.
pub fn compute_world_delta(
    base: &FleetWorldState,
    target: &FleetWorldState,
    intermediate_heads: &[FleetWorldHead],
    signers: &[(&str, &SigningKey)],
) -> Result<FleetWorldDelta, FleetWorldError> {
    verify_contiguous_head_chain(base.head(), intermediate_heads, target.head())?;

    let map_diff = diff_maps(base.profile(), base.snapshot(), target.snapshot())?;
    let diff_records: Vec<FleetDiffRecord> = map_diff.records.iter().map(FleetDiffRecord::from).collect();

    let base_refs: BTreeSet<&str> = base.snapshot().blocks.iter().map(|block| block.node_ref.as_str()).collect();
    let mut missing_blocks: Vec<WireEncodedBlock> = target
        .snapshot()
        .blocks
        .iter()
        .filter(|block| !base_refs.contains(block.node_ref.as_str()))
        .map(WireEncodedBlock::from)
        .collect();
    missing_blocks.sort_by(|a, b| a.node_ref.cmp(&b.node_ref));

    let target_root = WireProllyRoot::from(&target.snapshot().root);
    let missing_block_count = u32::try_from(missing_blocks.len())
        .map_err(|_| FleetWorldError::DeltaVerificationFailed("missing block count overflow".to_string()))?;

    let witness_digest = compute_delta_witness_digest(
        base.head(),
        intermediate_heads,
        target.head(),
        &target_root,
        &diff_records,
        &missing_blocks,
        map_diff.shared_node_count,
        map_diff.comparison.subtrees_not_traversed,
    )?;

    let mut signatures = Vec::with_capacity(signers.len());
    for (signer_id, signing_key) in signers {
        signatures.push(WitnessSignature::sign(
            FLEET_DELTA_WITNESS_SIG_DOMAIN,
            *signer_id,
            signing_key,
            &witness_digest,
        )?);
    }

    Ok(FleetWorldDelta {
        base_head: base.head().clone(),
        intermediate_heads: intermediate_heads.to_vec(),
        target_head: target.head().clone(),
        target_root,
        diff_records,
        missing_blocks,
        witness: DeltaWitness {
            shared_node_count: map_diff.shared_node_count,
            subtrees_not_traversed: map_diff.comparison.subtrees_not_traversed,
            missing_block_count,
            witness_digest,
            signatures,
        },
    })
}

/// Fail-closed verification and application of a [`FleetWorldDelta`] onto `base`.
///
/// Requires a mandatory [`WitnessQuorumPolicy`] (never optional) and verifies:
/// 1. Base head matches `base.head()`.
/// 2. Complete contiguous `base_head -> intermediate_heads -> target_head` epoch hash chain (`epoch
///    == prev + 1` via `checked_add`, exact `prev_world_head` linkage, matching branch).
/// 3. Canonical BLAKE3 `DeltaWitness` commitment over all heads, diff records, and missing blocks.
/// 4. Strict Ed25519 witness quorum (`VerifyingKey::verify_strict`, distinct trusted signers).
/// 5. Exact content-addressed Prolly-Tree closure reconstruction from `base` +
///    `delta.missing_blocks` (rejecting duplicate, conflicting, missing, or unreferenced smuggled
///    blocks).
/// 6. Full `molten_core::prolly_map::validate_snapshot` verification and namespace re-validation.
/// 7. Independent `diff_maps` cross-check of `diff_records` and structural witness counters.
pub fn apply_verified_world_delta(
    base: &FleetWorldState,
    delta: &FleetWorldDelta,
    witness_policy: &WitnessQuorumPolicy,
) -> Result<FleetWorldState, FleetWorldError> {
    if delta.base_head != *base.head() {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "base head mismatch: local epoch {} ({}) != delta base epoch {} ({})",
            base.head().epoch,
            base.head().world_head_digest,
            delta.base_head.epoch,
            delta.base_head.world_head_digest
        )));
    }

    verify_contiguous_head_chain(&delta.base_head, &delta.intermediate_heads, &delta.target_head)?;

    let expected_missing_count = u32::try_from(delta.missing_blocks.len())
        .map_err(|_| FleetWorldError::DeltaVerificationFailed("missing block count overflow".to_string()))?;
    if delta.witness.missing_block_count != expected_missing_count {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "witness missing_block_count ({}) != actual ({expected_missing_count})",
            delta.witness.missing_block_count
        )));
    }

    let recomputed_witness = compute_delta_witness_digest(
        &delta.base_head,
        &delta.intermediate_heads,
        &delta.target_head,
        &delta.target_root,
        &delta.diff_records,
        &delta.missing_blocks,
        delta.witness.shared_node_count,
        delta.witness.subtrees_not_traversed,
    )?;
    if recomputed_witness != delta.witness.witness_digest {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "delta witness digest mismatch: expected `{recomputed_witness}`, got `{}`",
            delta.witness.witness_digest
        )));
    }

    verify_witness_quorum(
        FLEET_DELTA_WITNESS_SIG_DOMAIN,
        &delta.witness.witness_digest,
        &delta.witness.signatures,
        witness_policy,
    )?;

    let target_root = delta.target_root.to_prolly_root();
    let reconstructed_blocks =
        assemble_target_closure(base.profile(), &base.snapshot().blocks, &delta.missing_blocks, &target_root)?;

    let target_snapshot = MapSnapshot {
        root: target_root,
        blocks: reconstructed_blocks,
    };

    let next_state =
        FleetWorldState::from_verified_snapshot(base.profile().clone(), target_snapshot, delta.target_head.clone())?;

    // Independently recompute diff_maps and ensure the claimed diff_records and structural witness
    // counters match 1-for-1.
    let actual_diff = diff_maps(base.profile(), base.snapshot(), next_state.snapshot())?;
    let actual_records: Vec<FleetDiffRecord> = actual_diff.records.iter().map(FleetDiffRecord::from).collect();
    if actual_records != delta.diff_records {
        return Err(FleetWorldError::DeltaVerificationFailed(
            "claimed delta diff_records diverge from cryptographically verified Prolly-Tree diff".to_string(),
        ));
    }
    if actual_diff.shared_node_count != delta.witness.shared_node_count
        || actual_diff.comparison.subtrees_not_traversed != delta.witness.subtrees_not_traversed
    {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "delta witness structural counts mismatch: claimed=(shared={}, skipped={}) actual=(shared={}, skipped={})",
            delta.witness.shared_node_count,
            delta.witness.subtrees_not_traversed,
            actual_diff.shared_node_count,
            actual_diff.comparison.subtrees_not_traversed,
        )));
    }

    Ok(next_state)
}

fn verify_contiguous_head_chain(
    base_head: &FleetWorldHead,
    intermediate_heads: &[FleetWorldHead],
    target_head: &FleetWorldHead,
) -> Result<(), FleetWorldError> {
    base_head.verify_self()?;
    target_head.verify_self()?;

    if base_head.branch_id != target_head.branch_id {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "branch mismatch: base=`{}`, target=`{}`",
            base_head.branch_id, target_head.branch_id
        )));
    }
    if target_head.epoch <= base_head.epoch {
        return Err(FleetWorldError::EpochViolation {
            current: base_head.epoch,
            candidate: target_head.epoch,
            detail: "delta target epoch must strictly exceed base epoch".to_string(),
        });
    }

    let expected_intermediate = target_head
        .epoch
        .checked_sub(base_head.epoch)
        .and_then(|span| span.checked_sub(1))
        .ok_or_else(|| FleetWorldError::DeltaVerificationFailed("invalid delta epoch span".to_string()))?;
    if expected_intermediate > MAX_DELTA_INTERMEDIATE_HEADS as u64 {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "delta spans {expected_intermediate} intermediate epochs (max={MAX_DELTA_INTERMEDIATE_HEADS})"
        )));
    }
    if intermediate_heads.len() as u64 != expected_intermediate {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "missing or extra intermediate heads: expected {expected_intermediate}, got {}",
            intermediate_heads.len()
        )));
    }

    let mut prev = base_head;
    for next in intermediate_heads.iter().chain(core::iter::once(target_head)) {
        next.verify_self()?;
        if next.branch_id != base_head.branch_id {
            return Err(FleetWorldError::DeltaVerificationFailed(format!(
                "intermediate head branch `{}` != base branch `{}`",
                next.branch_id, base_head.branch_id
            )));
        }
        let expected_epoch = prev.epoch.checked_add(1).ok_or_else(|| FleetWorldError::EpochViolation {
            current: prev.epoch,
            candidate: next.epoch,
            detail: "epoch counter overflow in head chain".to_string(),
        })?;
        if next.epoch != expected_epoch {
            return Err(FleetWorldError::EpochViolation {
                current: prev.epoch,
                candidate: next.epoch,
                detail: format!("non-contiguous head chain: expected epoch {expected_epoch}, got {}", next.epoch),
            });
        }
        if next.prev_world_head.as_ref() != Some(&prev.world_head_digest) {
            return Err(FleetWorldError::DeltaVerificationFailed(format!(
                "broken hash chain at epoch {}: prev_world_head does not match epoch {} digest `{}`",
                next.epoch, prev.epoch, prev.world_head_digest
            )));
        }
        prev = next;
    }

    Ok(())
}

fn assemble_target_closure(
    profile: &ProllyProfile,
    base_blocks: &[EncodedBlock],
    missing_blocks: &[WireEncodedBlock],
    target_root: &ProllyRoot,
) -> Result<Vec<EncodedBlock>, FleetWorldError> {
    let mut pool: BTreeMap<String, EncodedBlock> = BTreeMap::new();
    for block in base_blocks {
        pool.insert(block.node_ref.as_str().to_string(), block.clone());
    }

    let mut supplied_refs = BTreeSet::new();
    for wire in missing_blocks {
        if !supplied_refs.insert(wire.node_ref.clone()) {
            return Err(FleetWorldError::DeltaVerificationFailed(format!(
                "duplicate missing block `{}` in delta",
                wire.node_ref
            )));
        }
        let block = wire.to_encoded_block();
        if let Some(existing) = pool.get(&wire.node_ref) {
            if existing.bytes != block.bytes {
                return Err(FleetWorldError::DeltaVerificationFailed(format!(
                    "conflicting block bytes for existing node `{}`",
                    wire.node_ref
                )));
            }
        } else {
            pool.insert(wire.node_ref.clone(), block);
        }
    }

    // Walk reachable closure from target_root.top_node_ref with explicit cycle & height bounds.
    let mut visited = BTreeSet::new();
    let mut active = BTreeSet::new();
    let mut closure = BTreeMap::new();
    collect_reachable_blocks(
        profile,
        &pool,
        &target_root.top_node_ref,
        target_root.height,
        &mut visited,
        &mut active,
        &mut closure,
    )?;

    // Fail-closed: every block supplied in delta.missing_blocks must actually belong to the target
    // closure.
    for supplied in &supplied_refs {
        if !closure.contains_key(supplied) {
            return Err(FleetWorldError::DeltaVerificationFailed(format!(
                "unreferenced smuggled block `{supplied}` in delta"
            )));
        }
    }

    Ok(closure.into_values().collect())
}

fn collect_reachable_blocks(
    profile: &ProllyProfile,
    pool: &BTreeMap<String, EncodedBlock>,
    node_ref: &NodeRef,
    remaining_height: u16,
    visited: &mut BTreeSet<String>,
    active: &mut BTreeSet<String>,
    closure: &mut BTreeMap<String, EncodedBlock>,
) -> Result<(), FleetWorldError> {
    let key = node_ref.as_str();
    if visited.contains(key) {
        return Ok(());
    }
    if !active.insert(key.to_string()) {
        return Err(FleetWorldError::DeltaVerificationFailed(format!(
            "cycle detected in Prolly-Tree block graph at `{key}`"
        )));
    }
    let block = pool.get(key).ok_or_else(|| {
        FleetWorldError::DeltaVerificationFailed(format!("missing required Prolly-Tree block `{key}`"))
    })?;
    let decoded = decode_block(profile, block)?;
    match decoded {
        ProllyNode::Leaf(_) => {
            if remaining_height != 0 {
                return Err(FleetWorldError::DeltaVerificationFailed(format!(
                    "leaf block `{key}` encountered at non-zero remaining height {remaining_height}"
                )));
            }
        }
        ProllyNode::Internal(internal) => {
            let child_height = remaining_height.checked_sub(1).ok_or_else(|| {
                FleetWorldError::DeltaVerificationFailed(format!("internal block `{key}` encountered at height 0"))
            })?;
            for child in &internal.children {
                collect_reachable_blocks(profile, pool, &child.node_ref, child_height, visited, active, closure)?;
            }
        }
    }
    active.remove(key);
    visited.insert(key.to_string());
    closure.insert(key.to_string(), block.clone());
    Ok(())
}

fn compute_delta_witness_digest(
    base_head: &FleetWorldHead,
    intermediate_heads: &[FleetWorldHead],
    target_head: &FleetWorldHead,
    target_root: &WireProllyRoot,
    diff_records: &[FleetDiffRecord],
    missing_blocks: &[WireEncodedBlock],
    shared_node_count: u32,
    subtrees_not_traversed: u32,
) -> Result<DigestRef, FleetWorldError> {
    let mut hasher = domain_hasher(FLEET_DELTA_WITNESS_DOMAIN)?;
    hash_str(&mut hasher, b"base-world-head", base_head.world_head_digest.as_str())?;
    hasher.update_tagged_u64_le(b"base-epoch", base_head.epoch);
    hasher.update_tagged_u64_le(b"intermediate-head-count", intermediate_heads.len() as u64);
    for head in intermediate_heads {
        hasher.update_tagged_u64_le(b"intermediate-epoch", head.epoch);
        hash_str(&mut hasher, b"intermediate-world-head", head.world_head_digest.as_str())?;
    }
    hash_str(&mut hasher, b"target-world-head", target_head.world_head_digest.as_str())?;
    hasher.update_tagged_u64_le(b"target-epoch", target_head.epoch);
    hash_str(&mut hasher, b"target-root-ref", &target_root.root_ref)?;
    hash_str(&mut hasher, b"target-top-node", &target_root.top_node_ref)?;
    hasher.update_tagged_u64_le(b"target-height", u64::from(target_root.height));
    hasher.update_tagged_u64_le(b"target-entries", u64::from(target_root.entry_count));
    hasher.update_tagged_u64_le(b"shared-nodes", u64::from(shared_node_count));
    hasher.update_tagged_u64_le(b"subtrees-skipped", u64::from(subtrees_not_traversed));

    hasher.update_tagged_u64_le(b"diff-count", diff_records.len() as u64);
    for record in diff_records {
        hash_str(&mut hasher, b"diff-kind", record.kind.as_str())?;
        hash_bytes(&mut hasher, b"diff-key", &record.key)?;
        match &record.before {
            Some(bytes) => {
                hasher.update_tagged_u64_le(b"diff-has-before", 1);
                hash_bytes(&mut hasher, b"diff-before", bytes)?;
            }
            None => {
                hasher.update_tagged_u64_le(b"diff-has-before", 0);
            }
        }
        match &record.after {
            Some(bytes) => {
                hasher.update_tagged_u64_le(b"diff-has-after", 1);
                hash_bytes(&mut hasher, b"diff-after", bytes)?;
            }
            None => {
                hasher.update_tagged_u64_le(b"diff-has-after", 0);
            }
        }
    }

    hasher.update_tagged_u64_le(b"missing-block-count", missing_blocks.len() as u64);
    for block in missing_blocks {
        hash_str(&mut hasher, b"block-ref", &block.node_ref)?;
        let block_digest = blake3::hash(&block.bytes);
        hash_bytes(&mut hasher, b"block-blake3", block_digest.as_bytes())?;
    }

    Ok(finish_digest(hasher))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::namespace::VaultCatalogRootRecord;

    fn test_signing_key(seed: u8) -> SigningKey {
        let mut bytes = [0_u8; 32];
        for (idx, slot) in bytes.iter_mut().enumerate() {
            *slot = seed.wrapping_mul(29).wrapping_add(idx as u8).wrapping_add(3);
        }
        SigningKey::from_bytes(&bytes)
    }

    #[test]
    fn apply_delta_rejects_lying_diff_records_and_forged_counts_even_with_valid_signatures() {
        let base = FleetWorldState::genesis("fleet/unit").expect("genesis");
        let target = base
            .with_vault_catalog_root(1, VaultCatalogRootRecord {
                catalog_root: DigestRef::hash_domain_bytes("test.domain.v1", b"catalog-1").expect("digest"),
                catalog_epoch: 1,
                catalog_version: 1,
                encrypted_entry_count: 3,
            })
            .expect("target");

        let sk = test_signing_key(1);
        let quorum = WitnessQuorumPolicy::new(BTreeMap::from([("w1".to_string(), sk.verifying_key())]), 1)
            .expect("1-of-1 quorum");
        let original = compute_world_delta(&base, &target, &[], &[("w1", &sk)]).expect("delta");

        // Case 1: compromised signer strips diff_records AND re-signs the lying witness_digest.
        let mut lying_diff = original.clone();
        lying_diff.diff_records.clear();
        lying_diff.witness.witness_digest = compute_delta_witness_digest(
            &lying_diff.base_head,
            &lying_diff.intermediate_heads,
            &lying_diff.target_head,
            &lying_diff.target_root,
            &lying_diff.diff_records,
            &lying_diff.missing_blocks,
            lying_diff.witness.shared_node_count,
            lying_diff.witness.subtrees_not_traversed,
        )
        .expect("rehash");
        lying_diff.witness.signatures = vec![
            WitnessSignature::sign(FLEET_DELTA_WITNESS_SIG_DOMAIN, "w1", &sk, &lying_diff.witness.witness_digest)
                .expect("sign"),
        ];
        assert!(matches!(
            apply_verified_world_delta(&base, &lying_diff, &quorum),
            Err(FleetWorldError::DeltaVerificationFailed(_))
        ));

        // Case 2: compromised signer forges shared_node_count AND re-signs the lying witness_digest.
        let mut lying_counts = original;
        lying_counts.witness.shared_node_count = lying_counts.witness.shared_node_count.saturating_add(99);
        lying_counts.witness.witness_digest = compute_delta_witness_digest(
            &lying_counts.base_head,
            &lying_counts.intermediate_heads,
            &lying_counts.target_head,
            &lying_counts.target_root,
            &lying_counts.diff_records,
            &lying_counts.missing_blocks,
            lying_counts.witness.shared_node_count,
            lying_counts.witness.subtrees_not_traversed,
        )
        .expect("rehash");
        lying_counts.witness.signatures = vec![
            WitnessSignature::sign(FLEET_DELTA_WITNESS_SIG_DOMAIN, "w1", &sk, &lying_counts.witness.witness_digest)
                .expect("sign"),
        ];
        assert!(matches!(
            apply_verified_world_delta(&base, &lying_counts, &quorum),
            Err(FleetWorldError::DeltaVerificationFailed(_))
        ));
    }
}
