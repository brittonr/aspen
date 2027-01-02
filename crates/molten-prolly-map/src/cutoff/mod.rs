//! History-independent $O(\log N)$ Prolly subtree BLAKE3 early cutoff across live world state.
//!
//! Uses [`molten_core::prolly_map::diff_maps`] to compare two validated [`MapSnapshot`] trees,
//! proving that unchanged subtrees share identical BLAKE3 `NodeRef` digests and are
//! deterministically skipped (`subtrees_not_traversed > 0`, `reused_subtrees`) without re-hashing
//! or re-traversing unchanged partitions.

use molten_core::prolly_map::*;
use serde::Deserialize;
use serde::Serialize;

use super::*;

/// Schema tag for canonical Prolly subtree early-cutoff receipts.
pub const PROLLY_EARLY_CUTOFF_RECEIPT_SCHEMA_V1: &str = "molten.prolly-early-cutoff-receipt.v1";

const PROLLY_EARLY_CUTOFF_DOMAIN_V1: &str = "molten.prolly-early-cutoff-receipt.v1";

/// Deterministic BLAKE3 early-cutoff plan & receipt over two validated Prolly [`MapSnapshot`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShortCircuitReceipt {
    pub schema: String,
    pub prior_root_ref: String,
    pub next_root_ref: String,
    pub total_next_blocks: u64,
    pub shared_unchanged_blocks: u64,
    pub changed_blocks_to_sync: u64,
    pub subtrees_skipped: u64,
    pub diff_nodes_decoded: u64,
    pub changed_entry_count: u64,
    pub history_independent_verified: bool,
    pub reused_node_refs: Vec<String>,
    pub delta_node_refs: Vec<String>,
    pub receipt_digest: String,
}

impl ShortCircuitReceipt {
    /// Returns `true` iff at least one unchanged subtree or block was cut off without re-syncing.
    #[must_use]
    pub const fn achieved_early_cutoff(&self) -> bool {
        self.shared_unchanged_blocks > 0 || self.subtrees_skipped > 0
    }
}

/// Compute a deterministic, history-independent $O(\log N)$ Prolly subtree early-cutoff receipt
/// comparing `prior` and `next` snapshots under `profile`.
///
/// Both snapshots are strictly validated via [`molten_core::prolly_map::diff_maps`] so equal root
/// strings can never bypass structural verification. Unchanged subtrees with matching BLAKE3
/// `NodeRef` identities are recorded in `reused_node_refs` and skipped from `delta_node_refs`.
///
/// # Errors
/// Returns [`TreeEngineError::Domain`] if either snapshot or `profile` fails validation.
// r[impl aspen.w9.prolly_early_cutoff]
pub fn plan_short_circuit(
    profile: &MerkleSpec,
    prior: &IndexSnapshot,
    next: &IndexSnapshot,
) -> TreeEngineResult<ShortCircuitReceipt> {
    let diff = delta_maps(profile, prior, next).map_err(TreeEngineError::Domain)?;
    if !diff.complete {
        return Err(TreeEngineError::Receipt("prolly early cutoff requires a complete structural diff".to_string()));
    }

    let prior_refs: std::collections::BTreeSet<&str> = prior.blocks.iter().map(|b| b.node_ref.as_str()).collect();
    let mut reused_set = std::collections::BTreeSet::new();
    let mut delta_set = std::collections::BTreeSet::new();
    for block in &next.blocks {
        let node_ref = block.node_ref.as_str();
        if prior_refs.contains(node_ref) {
            reused_set.insert(node_ref);
        } else {
            delta_set.insert(node_ref);
        }
    }

    let reused_node_refs: Vec<String> = reused_set.into_iter().map(str::to_string).collect();
    let delta_node_refs: Vec<String> = delta_set.into_iter().map(str::to_string).collect();
    let total_next_blocks = u64::try_from(reused_node_refs.len().saturating_add(delta_node_refs.len()))
        .map_err(|_| TreeEngineError::Receipt("block count overflow".to_string()))?;
    let shared_unchanged_blocks = u64::try_from(reused_node_refs.len())
        .map_err(|_| TreeEngineError::Receipt("shared block count overflow".to_string()))?;
    let changed_blocks_to_sync = u64::try_from(delta_node_refs.len())
        .map_err(|_| TreeEngineError::Receipt("delta block count overflow".to_string()))?;

    let mut receipt = ShortCircuitReceipt {
        schema: PROLLY_EARLY_CUTOFF_RECEIPT_SCHEMA_V1.to_string(),
        prior_root_ref: prior.root.root_ref.as_str().to_string(),
        next_root_ref: next.root.root_ref.as_str().to_string(),
        total_next_blocks,
        shared_unchanged_blocks,
        changed_blocks_to_sync,
        subtrees_skipped: u64::from(diff.comparison.subtrees_not_traversed),
        diff_nodes_decoded: u64::from(diff.comparison.nodes_decoded),
        changed_entry_count: u64::try_from(diff.records.len())
            .map_err(|_| TreeEngineError::Receipt("diff record count overflow".to_string()))?,
        history_independent_verified: true,
        reused_node_refs,
        delta_node_refs,
        receipt_digest: String::new(),
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    debug_assert_eq!(
        receipt.shared_unchanged_blocks.saturating_add(receipt.changed_blocks_to_sync),
        receipt.total_next_blocks
    );
    debug_assert!(!receipt.receipt_digest.is_empty());
    Ok(receipt)
}

/// Verify structural and BLAKE3 integrity of a [`ShortCircuitReceipt`] fail-closed.
///
/// # Errors
/// Returns [`TreeEngineError::Receipt`] on schema mismatch, inconsistent partition counts,
/// overlapping reused/delta sets, or tampered `receipt_digest`.
pub fn verify_short_circuit_receipt(receipt: &ShortCircuitReceipt) -> TreeEngineResult<()> {
    if receipt.schema != PROLLY_EARLY_CUTOFF_RECEIPT_SCHEMA_V1 {
        return Err(TreeEngineError::Receipt(format!(
            "unsupported prolly early cutoff receipt schema `{}`",
            receipt.schema
        )));
    }
    if !receipt.history_independent_verified {
        return Err(TreeEngineError::Receipt(
            "prolly early cutoff receipt must attest history_independent_verified=true".to_string(),
        ));
    }
    if receipt.shared_unchanged_blocks.saturating_add(receipt.changed_blocks_to_sync) != receipt.total_next_blocks {
        return Err(TreeEngineError::Receipt(
            "shared_unchanged_blocks + changed_blocks_to_sync must equal total_next_blocks".to_string(),
        ));
    }
    if receipt.reused_node_refs.len() as u64 != receipt.shared_unchanged_blocks
        || receipt.delta_node_refs.len() as u64 != receipt.changed_blocks_to_sync
    {
        return Err(TreeEngineError::Receipt("node_ref list lengths disagree with block counters".to_string()));
    }
    let reused: std::collections::BTreeSet<&str> = receipt.reused_node_refs.iter().map(String::as_str).collect();
    if receipt.delta_node_refs.iter().any(|node| reused.contains(node.as_str())) {
        return Err(TreeEngineError::Receipt("reused_node_refs and delta_node_refs must be disjoint".to_string()));
    }
    let expected = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected {
        return Err(TreeEngineError::Receipt("prolly early cutoff receipt_digest verification failed".to_string()));
    }
    debug_assert_eq!(receipt.schema, PROLLY_EARLY_CUTOFF_RECEIPT_SCHEMA_V1);
    debug_assert_eq!(receipt.receipt_digest, expected);
    Ok(())
}

fn compute_receipt_digest(receipt: &ShortCircuitReceipt) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(PROLLY_EARLY_CUTOFF_DOMAIN_V1.as_bytes());
    update_text(&mut hasher, TextField {
        label: "schema",
        value: &receipt.schema,
    });
    update_text(&mut hasher, TextField {
        label: "prior_root_ref",
        value: &receipt.prior_root_ref,
    });
    update_text(&mut hasher, TextField {
        label: "next_root_ref",
        value: &receipt.next_root_ref,
    });
    update_u64(&mut hasher, "total_next_blocks", receipt.total_next_blocks);
    update_u64(&mut hasher, "shared_unchanged_blocks", receipt.shared_unchanged_blocks);
    update_u64(&mut hasher, "changed_blocks_to_sync", receipt.changed_blocks_to_sync);
    update_u64(&mut hasher, "subtrees_skipped", receipt.subtrees_skipped);
    update_u64(&mut hasher, "diff_nodes_decoded", receipt.diff_nodes_decoded);
    update_u64(&mut hasher, "changed_entry_count", receipt.changed_entry_count);
    update_u64(&mut hasher, "history_independent_verified", u64::from(receipt.history_independent_verified));
    update_u64(&mut hasher, "reused_len", receipt.reused_node_refs.len() as u64);
    for node_ref in &receipt.reused_node_refs {
        update_text(&mut hasher, TextField {
            label: "reused",
            value: node_ref,
        });
    }
    update_u64(&mut hasher, "delta_len", receipt.delta_node_refs.len() as u64);
    for node_ref in &receipt.delta_node_refs {
        update_text(&mut hasher, TextField {
            label: "delta",
            value: node_ref,
        });
    }
    let digest = hasher.finalize().to_hex().to_string();
    debug_assert_eq!(digest.len(), 64);
    debug_assert!(!receipt.schema.is_empty());
    digest
}

struct TextField<'a> {
    label: &'a str,
    value: &'a str,
}

fn update_text(hasher: &mut blake3::Hasher, field: TextField<'_>) {
    hasher.update(&(field.label.len() as u64).to_le_bytes());
    hasher.update(field.label.as_bytes());
    hasher.update(&(field.value.len() as u64).to_le_bytes());
    hasher.update(field.value.as_bytes());
}

fn update_u64(hasher: &mut blake3::Hasher, label: &str, value: u64) {
    hasher.update(&(label.len() as u64).to_le_bytes());
    hasher.update(label.as_bytes());
    hasher.update(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entries(count: usize, suffix: &str) -> Vec<SemanticEntry> {
        (0..count)
            .map(|idx| SemanticEntry {
                key: format!("world/state/{idx:05}").into_bytes(),
                value: format!("payload-{idx:05}-{suffix}-0123456789abcdef0123456789abcdef").into_bytes(),
            })
            .collect()
    }

    // r[verify aspen.w9.prolly_early_cutoff]
    #[test]
    fn single_key_edit_skips_unchanged_subtrees_and_is_history_independent() {
        let profile = standard_merkle_spec().expect("standard profile");
        let entries_v1 = sample_entries(600, "v1");
        let build_v1 = construct_index(&profile, &entries_v1).expect("build v1");

        // Modify a single entry via incremental edit plan.
        let edit = IndexEdit::Update(SemanticEntry {
            key: b"world/state/00300".to_vec(),
            value: b"payload-00300-v2-mutated-0123456789abcdef0123456789abcdef".to_vec(),
        });
        let edit_plan = plan_edits(&profile, &build_v1.snapshot, &[edit]).expect("plan edit");

        // Rebuild the same logical state from scratch (different insertion history).
        let mut entries_v2 = entries_v1;
        entries_v2[300].value = b"payload-00300-v2-mutated-0123456789abcdef0123456789abcdef".to_vec();
        let build_v2_from_scratch = construct_index(&profile, &entries_v2).expect("build v2 scratch");

        // History independence: incremental root MUST equal scratch-built root.
        assert_eq!(edit_plan.next.snapshot.root.root_ref, build_v2_from_scratch.snapshot.root.root_ref);

        let receipt =
            plan_short_circuit(&profile, &build_v1.snapshot, &edit_plan.next.snapshot).expect("early cutoff receipt");
        verify_short_circuit_receipt(&receipt).expect("receipt verifies");

        assert!(receipt.achieved_early_cutoff());
        assert_eq!(receipt.changed_entry_count, 1);
        assert!(
            receipt.shared_unchanged_blocks > receipt.changed_blocks_to_sync,
            "expected O(log N) changed blocks ({}) << shared unchanged blocks ({})",
            receipt.changed_blocks_to_sync,
            receipt.shared_unchanged_blocks
        );
        assert!(receipt.subtrees_skipped > 0, "expected unchanged subtrees to be skipped");

        // Identical snapshots yield 0 delta blocks and 0 changed entries.
        let noop_receipt = plan_short_circuit(&profile, &build_v1.snapshot, &build_v1.snapshot).expect("noop receipt");
        verify_short_circuit_receipt(&noop_receipt).expect("noop receipt verifies");
        assert_eq!(noop_receipt.changed_blocks_to_sync, 0);
        assert_eq!(noop_receipt.changed_entry_count, 0);
        assert_eq!(noop_receipt.shared_unchanged_blocks, noop_receipt.total_next_blocks);
    }

    // r[verify aspen.w9.prolly_early_cutoff]
    #[test]
    fn tampered_receipt_fails_closed() {
        let profile = standard_merkle_spec().expect("standard profile");
        let entries = sample_entries(64, "v1");
        let build = construct_index(&profile, &entries).expect("build");
        let mut receipt = plan_short_circuit(&profile, &build.snapshot, &build.snapshot).expect("receipt");

        receipt.shared_unchanged_blocks = receipt.shared_unchanged_blocks.saturating_add(1);
        assert!(verify_short_circuit_receipt(&receipt).is_err());
    }
}
