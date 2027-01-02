//! Deterministic BLAKE3 + packed-Preserves `ReplicaIdentity` implementation for
//! `molten-raft-core`.

use molten_raft_core::identity::ReplicaIdentity;
use molten_raft_core::reconfig::MembershipConfigIdentity;

/// Canonical BLAKE3 packed-Preserves identity implementation for `molten-raft-core`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClusterNodeIdentity;

impl ClusterNodeIdentity {
    fn entry_value(entry: &molten_raft_core::model::ReplicatedEntry) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::record("molten-raft-entry-v1", vec![
            molten_preserves_core::build::u64_value(entry.index),
            molten_preserves_core::build::u64_value(entry.term),
            molten_preserves_core::build::string(&entry.request_ref),
            molten_preserves_core::build::string(&entry.command_ref),
            molten_preserves_core::build::string(&entry.command_schema_ref),
        ])
    }
}

/// Hash raw bytes into a canonical `blake3:<64-hex>` content reference.
#[must_use]
pub fn content_ref_bytes(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

/// Domain prefix separating canonical content references derived by [`labeled_ref`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefDomain<'a>(pub &'a str);

/// Derive a domain-separated canonical `blake3:<64-hex>` reference from `(domain, label)`.
#[must_use]
pub fn labeled_ref(domain: RefDomain<'_>, label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record("molten-raft-ref-v1", vec![
        molten_preserves_core::build::string(domain.0),
        molten_preserves_core::build::string(label),
    ]))
}

impl ReplicaIdentity for ClusterNodeIdentity {
    fn election_timer_ref(
        &self,
        timer: &molten_raft_core::identity::ElectionTimer<'_>,
    ) -> Result<String, molten_raft_core::denial::IdentityError> {
        Ok(molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
            "molten-raft-election-timer-v1",
            vec![
                molten_preserves_core::build::string(timer.group_binding_ref),
                molten_preserves_core::build::string(timer.node_id),
                molten_preserves_core::build::u64_value(timer.service_generation),
                molten_preserves_core::build::u64_value(timer.term),
                molten_preserves_core::build::u64_value(timer.sequence),
            ],
        )))
    }

    fn snapshot_ref(
        &self,
        snapshot: &molten_raft_core::model::ReplicaSnapshot,
    ) -> Result<String, molten_raft_core::denial::IdentityError> {
        Ok(molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
            "molten-raft-snapshot-v1",
            vec![
                molten_preserves_core::build::string(&snapshot.group_binding_ref),
                molten_preserves_core::build::string(&snapshot.membership_ref),
                molten_preserves_core::build::u64_value(snapshot.config_epoch),
                molten_preserves_core::build::u64_value(snapshot.fencing_epoch),
                molten_preserves_core::build::u64_value(snapshot.last_included_index),
                molten_preserves_core::build::u64_value(snapshot.last_included_term),
                molten_preserves_core::build::string(&snapshot.application_state_ref),
                molten_preserves_core::build::sequence(
                    snapshot
                        .completed_requests
                        .iter()
                        .map(|(req, idx)| {
                            molten_preserves_core::build::record("completed", vec![
                                molten_preserves_core::build::string(req),
                                molten_preserves_core::build::u64_value(*idx),
                            ])
                        })
                        .collect(),
                ),
            ],
        )))
    }

    fn recovery_corpus_ref(
        &self,
        corpus: &molten_raft_core::identity::RecoveryCorpus<'_>,
    ) -> Result<String, molten_raft_core::denial::IdentityError> {
        Ok(molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
            "molten-raft-recovery-corpus-v1",
            vec![
                molten_preserves_core::build::u64_value(corpus.term),
                molten_preserves_core::build::u64_value(corpus.commit_index),
                corpus.snapshot.map_or_else(
                    || molten_preserves_core::build::record("none", Vec::new()),
                    |snapshot| {
                        molten_preserves_core::build::record("some", vec![molten_preserves_core::build::string(
                            &snapshot.snapshot_ref,
                        )])
                    },
                ),
                molten_preserves_core::build::sequence(corpus.log.iter().map(Self::entry_value).collect()),
            ],
        )))
    }

    fn recovery_barrier_ref(
        &self,
        timer_ref: &str,
        term: u64,
    ) -> Result<String, molten_raft_core::denial::IdentityError> {
        Ok(molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
            "molten-raft-recovery-barrier-v1",
            vec![
                molten_preserves_core::build::string(timer_ref),
                molten_preserves_core::build::u64_value(term),
            ],
        )))
    }

    fn entry_ref(
        &self,
        entry: &molten_raft_core::model::ReplicatedEntry,
    ) -> Result<String, molten_raft_core::denial::IdentityError> {
        Ok(molten_preserves_core::build::canonical_hash(&Self::entry_value(entry)))
    }
}

// r[impl molten.consensus.dynamic_membership_and_multiraft]
impl MembershipConfigIdentity for ClusterNodeIdentity {
    fn membership_config_ref(
        &self,
        config: &molten_raft_core::reconfig::MembershipConfig,
    ) -> Result<String, molten_raft_core::denial::IdentityError> {
        let voters = config.voters.iter().map(molten_preserves_core::build::string).collect();
        let witnesses = config.witnesses.iter().map(molten_preserves_core::build::string).collect();
        let learners = config.learners.iter().map(molten_preserves_core::build::string).collect();
        Ok(molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
            "molten-raft-dynamic-config-v1",
            vec![
                molten_preserves_core::build::u64_value(config.config_epoch),
                molten_preserves_core::build::sequence(voters),
                molten_preserves_core::build::sequence(witnesses),
                molten_preserves_core::build::sequence(learners),
            ],
        )))
    }
}
