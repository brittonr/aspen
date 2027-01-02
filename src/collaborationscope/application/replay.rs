use super::super::*;

/// The pinned verifier's replay port, persisted through the same admitted
/// durability mechanism as application commits. Exhaustion and uncertainty deny.
pub struct NonceLedger {
    store: std::sync::Mutex<Database>,
}

#[derive(Clone, Copy)]
pub(crate) struct LogEntry<'a> {
    pub(crate) key_ref: &'a str,
    pub(crate) digest: &'a str,
}

impl NonceLedger {
    pub fn new(store: Database) -> Self {
        Self {
            store: std::sync::Mutex::new(store),
        }
    }

    pub(crate) fn reserve(&self, entry: LogEntry<'_>) -> Result<(), basalt::ucan::HolderInvocationReplayError> {
        self.store
            .lock()
            .map_err(|_| basalt::ucan::HolderInvocationReplayError::Backend)?
            .reserve_replay(entry)
    }
}

impl basalt::ucan::HolderInvocationReplayAdmission for NonceLedger {
    fn admit_holder_invocation(
        &self,
        candidate: &basalt::ucan::HolderInvocationReplayCandidate<'_>,
    ) -> Result<(), basalt::ucan::HolderInvocationReplayError> {
        let audience = crate::codec::record("collaboration-replay-audience-v1", vec![crate::codec::string(
            candidate.audience().as_str(),
        )]);
        let audience_ref =
            crate::codec::canonical_hash(&audience).map_err(|_| basalt::ucan::HolderInvocationReplayError::Backend)?;
        let nonce_ref = crate::codec::content_ref_from_bytes(candidate.nonce().as_bytes());
        let key = crate::codec::record("collaboration-replay-key-v1", vec![
            crate::codec::string(audience_ref),
            crate::codec::string(nonce_ref),
        ]);
        let key_ref =
            crate::codec::canonical_hash(&key).map_err(|_| basalt::ucan::HolderInvocationReplayError::Backend)?;
        let digest = format!("blake3:{}", blake3::Hash::from(*candidate.request_digest().as_bytes()));
        self.reserve(LogEntry {
            key_ref: &key_ref,
            digest: &digest,
        })
    }
}
