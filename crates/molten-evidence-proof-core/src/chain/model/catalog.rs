//! The chain index: every parsed chain artifact of one ledger, keyed for traversal.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChainIndex {
    pub links_by_ref: alloc::collections::BTreeMap<String, ChainLink>,
    pub links_by_chain: alloc::collections::BTreeMap<ChainScope, alloc::collections::BTreeSet<String>>,
    pub children_by_parent: alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>>,
    pub links_by_sequence: alloc::collections::BTreeMap<(ChainScope, u64), alloc::collections::BTreeSet<String>>,
    pub links_by_payload: alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>>,
    pub heads_by_chain: alloc::collections::BTreeMap<ChainScope, alloc::collections::BTreeSet<String>>,
    pub predicate_receipts_by_ref: alloc::collections::BTreeMap<String, ChainPredicateReceipt>,
    pub predicate_receipts_by_predicate: alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>>,
    pub fork_evidence_by_ref: alloc::collections::BTreeMap<String, ChainForkRecord>,
    pub fork_evidence_by_chain: alloc::collections::BTreeMap<ChainScope, alloc::collections::BTreeSet<String>>,
    pub fork_evidence_by_parent: alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>>,
    pub anchors_by_ref: alloc::collections::BTreeMap<String, ChainAnchor>,
    pub anchors_by_chain: alloc::collections::BTreeMap<ChainScope, alloc::collections::BTreeSet<String>>,
    pub anchor_links_by_chain: alloc::collections::BTreeMap<ChainScope, alloc::collections::BTreeSet<String>>,
    pub checkpoints_by_ref: alloc::collections::BTreeMap<String, ChainCheckpoint>,
    pub checkpoints_by_chain: alloc::collections::BTreeMap<ChainScope, alloc::collections::BTreeSet<String>>,
    pub checkpoint_heads_by_chain: alloc::collections::BTreeMap<ChainScope, alloc::collections::BTreeSet<String>>,
}

impl ChainIndex {
    pub fn links_for_chain(&self, chain: &ChainScope) -> Vec<String> {
        sorted_refs(self.links_by_chain.get(chain))
    }

    pub fn heads_for_chain(&self, chain: &ChainScope) -> Vec<String> {
        sorted_refs(self.heads_by_chain.get(chain))
    }

    pub fn children_for_parent(&self, parent_ref: &str) -> Vec<String> {
        sorted_refs(self.children_by_parent.get(parent_ref))
    }

    pub fn links_for_payload(&self, payload_ref: &str) -> Vec<String> {
        sorted_refs(self.links_by_payload.get(payload_ref))
    }

    pub fn links_for_sequence(&self, chain: &ChainScope, sequence: u64) -> Vec<String> {
        sorted_refs(self.links_by_sequence.get(&(chain.clone(), sequence)))
    }

    pub fn predicate_receipts_for_predicate(&self, predicate: &str) -> Vec<String> {
        sorted_refs(self.predicate_receipts_by_predicate.get(predicate))
    }

    pub fn fork_evidence_for_chain(&self, chain: &ChainScope) -> Vec<String> {
        sorted_refs(self.fork_evidence_by_chain.get(chain))
    }

    pub fn fork_evidence_for_parent(&self, parent_ref: &str) -> Vec<String> {
        sorted_refs(self.fork_evidence_by_parent.get(parent_ref))
    }

    pub fn anchors_for_chain(&self, chain: &ChainScope) -> Vec<String> {
        sorted_refs(self.anchors_by_chain.get(chain))
    }

    pub fn anchor_links_for_chain(&self, chain: &ChainScope) -> Vec<String> {
        sorted_refs(self.anchor_links_by_chain.get(chain))
    }

    pub fn checkpoints_for_chain(&self, chain: &ChainScope) -> Vec<String> {
        sorted_refs(self.checkpoints_by_chain.get(chain))
    }

    pub fn checkpoint_heads_for_chain(&self, chain: &ChainScope) -> Vec<String> {
        sorted_refs(self.checkpoint_heads_by_chain.get(chain))
    }

    /// Indexes a parsed link stored under `entry_ref`.
    pub fn insert_link(&mut self, entry_ref: &str, link: ChainLink) -> Result<()> {
        ensure_entry_ref(EntryRefCheck {
            kind: "chain-link",
            entry_ref,
            parsed_ref: &link.link_ref,
        })?;
        let link_ref = &link.link_ref;
        self.links_by_chain.entry(link.chain.clone()).or_default().insert(link_ref.clone());
        self.links_by_sequence
            .entry((link.chain.clone(), link.sequence))
            .or_default()
            .insert(link_ref.clone());
        self.links_by_payload.entry(link.payload.artifact_ref.clone()).or_default().insert(link_ref.clone());
        if let Some(parent_ref) = &link.previous_link_ref {
            self.children_by_parent.entry(parent_ref.clone()).or_default().insert(link_ref.clone());
        }
        self.links_by_ref.insert(link_ref.clone(), link);
        Ok(())
    }

    /// Indexes a parsed predicate receipt stored under `entry_ref`.
    pub fn insert_predicate_receipt(&mut self, entry_ref: &str, receipt: ChainPredicateReceipt) -> Result<()> {
        ensure_entry_ref(EntryRefCheck {
            kind: "chain-predicate-receipt",
            entry_ref,
            parsed_ref: &receipt.receipt_ref,
        })?;
        self.predicate_receipts_by_predicate
            .entry(receipt.predicate.clone())
            .or_default()
            .insert(receipt.receipt_ref.clone());
        self.predicate_receipts_by_ref.insert(receipt.receipt_ref.clone(), receipt);
        Ok(())
    }

    /// Indexes parsed fork evidence stored under `entry_ref`.
    pub fn insert_fork_evidence(&mut self, entry_ref: &str, fork: ChainForkRecord) -> Result<()> {
        ensure_entry_ref(EntryRefCheck {
            kind: "chain-fork-evidence",
            entry_ref,
            parsed_ref: &fork.evidence_ref,
        })?;
        self.fork_evidence_by_chain.entry(fork.chain.clone()).or_default().insert(fork.evidence_ref.clone());
        if let Some(parent_ref) = &fork.parent_ref {
            self.fork_evidence_by_parent
                .entry(parent_ref.clone())
                .or_default()
                .insert(fork.evidence_ref.clone());
        }
        self.fork_evidence_by_ref.insert(fork.evidence_ref.clone(), fork);
        Ok(())
    }

    /// Indexes a parsed anchor stored under `entry_ref`.
    pub fn insert_anchor(&mut self, entry_ref: &str, anchor: ChainAnchor) -> Result<()> {
        ensure_entry_ref(EntryRefCheck {
            kind: "chain-anchor",
            entry_ref,
            parsed_ref: &anchor.anchor_ref,
        })?;
        self.anchors_by_chain.entry(anchor.chain.clone()).or_default().insert(anchor.anchor_ref.clone());
        self.anchor_links_by_chain.entry(anchor.chain.clone()).or_default().insert(anchor.link_ref.clone());
        self.anchors_by_ref.insert(anchor.anchor_ref.clone(), anchor);
        Ok(())
    }

    /// Indexes a parsed checkpoint stored under `entry_ref`.
    pub fn insert_checkpoint(&mut self, entry_ref: &str, checkpoint: ChainCheckpoint) -> Result<()> {
        ensure_entry_ref(EntryRefCheck {
            kind: "chain-checkpoint",
            entry_ref,
            parsed_ref: &checkpoint.checkpoint_ref,
        })?;
        self.checkpoints_by_chain
            .entry(checkpoint.chain.clone())
            .or_default()
            .insert(checkpoint.checkpoint_ref.clone());
        self.checkpoint_heads_by_chain
            .entry(checkpoint.chain.clone())
            .or_default()
            .insert(checkpoint.head_ref.clone());
        self.checkpoints_by_ref.insert(checkpoint.checkpoint_ref.clone(), checkpoint);
        Ok(())
    }

    /// Derives each chain's heads: its links that no other link names as previous.
    pub fn finish_heads(&mut self) -> Result<()> {
        for (chain, links) in &self.links_by_chain {
            let mut heads = links.clone();
            for link_ref in links {
                let Some(link) = self.links_by_ref.get(link_ref) else {
                    return Err(KernelError::invalid(format!("chain index missing link {link_ref}")));
                };
                if let Some(parent_ref) = &link.previous_link_ref {
                    heads.remove(parent_ref);
                }
            }
            self.heads_by_chain.insert(chain.clone(), heads);
        }
        Ok(())
    }
}

struct EntryRefCheck<'a> {
    kind: &'a str,
    entry_ref: &'a str,
    parsed_ref: &'a str,
}

fn ensure_entry_ref(check: EntryRefCheck<'_>) -> Result<()> {
    if check.parsed_ref == check.entry_ref {
        return Ok(());
    }
    Err(KernelError::invalid(format!(
        "ledger {} ref mismatch: index entry {} parsed as {}",
        check.kind, check.entry_ref, check.parsed_ref
    )))
}

fn sorted_refs(refs: Option<&alloc::collections::BTreeSet<String>>) -> Vec<String> {
    refs.map_or_else(Vec::new, |refs| refs.iter().cloned().collect())
}
