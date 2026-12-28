//! Deterministic BLAKE3 + packed-Preserves `ReplicaIdentity` implementation for
//! `molten-raft-core`.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::sequence;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_raft_core::denial::IdentityError;
use molten_raft_core::identity::ElectionTimer;
use molten_raft_core::identity::RecoveryCorpus;
use molten_raft_core::identity::ReplicaIdentity;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicatedEntry;
use molten_raft_core::reconfig::MembershipConfig;
use molten_raft_core::reconfig::MembershipConfigIdentity;

/// Canonical BLAKE3 packed-Preserves identity implementation for `molten-raft-core`.
#[derive(Clone, Copy, Debug, Default)]
pub struct MoltenRaftIdentity;

impl MoltenRaftIdentity {
    fn entry_value(entry: &ReplicatedEntry) -> molten_preserves_core::model::PackedValue {
        record("molten-raft-entry-v1", vec![
            u64_value(entry.index),
            u64_value(entry.term),
            string(&entry.request_ref),
            string(&entry.command_ref),
            string(&entry.command_schema_ref),
        ])
    }
}

/// Hash raw bytes into a canonical `blake3:<64-hex>` content reference.
#[must_use]
pub fn content_ref_bytes(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

/// Derive a domain-separated canonical `blake3:<64-hex>` reference from `(domain, label)`.
#[must_use]
pub fn labeled_ref(domain: &str, label: &str) -> String {
    canonical_hash(&record("molten-raft-ref-v1", vec![string(domain), string(label)]))
}

impl ReplicaIdentity for MoltenRaftIdentity {
    fn election_timer_ref(&self, timer: &ElectionTimer<'_>) -> Result<String, IdentityError> {
        Ok(canonical_hash(&record("molten-raft-election-timer-v1", vec![
            string(timer.group_binding_ref),
            string(timer.node_id),
            u64_value(timer.service_generation),
            u64_value(timer.term),
            u64_value(timer.sequence),
        ])))
    }

    fn snapshot_ref(&self, snapshot: &ReplicaSnapshot) -> Result<String, IdentityError> {
        let requests = snapshot
            .completed_requests
            .iter()
            .map(|(req, idx)| record("completed", vec![string(req), u64_value(*idx)]))
            .collect();
        Ok(canonical_hash(&record("molten-raft-snapshot-v1", vec![
            string(&snapshot.group_binding_ref),
            string(&snapshot.membership_ref),
            u64_value(snapshot.config_epoch),
            u64_value(snapshot.fencing_epoch),
            u64_value(snapshot.last_included_index),
            u64_value(snapshot.last_included_term),
            string(&snapshot.application_state_ref),
            sequence(requests),
        ])))
    }

    fn recovery_corpus_ref(&self, corpus: &RecoveryCorpus<'_>) -> Result<String, IdentityError> {
        let snap = corpus.snapshot.map_or_else(
            || record("none", Vec::new()),
            |snapshot| record("some", vec![string(&snapshot.snapshot_ref)]),
        );
        let entries = corpus.log.iter().map(Self::entry_value).collect();
        Ok(canonical_hash(&record("molten-raft-recovery-corpus-v1", vec![
            u64_value(corpus.term),
            u64_value(corpus.commit_index),
            snap,
            sequence(entries),
        ])))
    }

    fn recovery_barrier_ref(&self, timer_ref: &str, term: u64) -> Result<String, IdentityError> {
        Ok(canonical_hash(&record("molten-raft-recovery-barrier-v1", vec![string(timer_ref), u64_value(term)])))
    }

    fn entry_ref(&self, entry: &ReplicatedEntry) -> Result<String, IdentityError> {
        Ok(canonical_hash(&Self::entry_value(entry)))
    }
}

// r[impl molten.consensus.dynamic_membership_and_multiraft]
impl MembershipConfigIdentity for MoltenRaftIdentity {
    fn membership_config_ref(&self, config: &MembershipConfig) -> Result<String, IdentityError> {
        let voters = config.voters.iter().map(string).collect();
        let witnesses = config.witnesses.iter().map(string).collect();
        let learners = config.learners.iter().map(string).collect();
        Ok(canonical_hash(&record("molten-raft-dynamic-config-v1", vec![
            u64_value(config.config_epoch),
            sequence(voters),
            sequence(witnesses),
            sequence(learners),
        ])))
    }
}
