//! Simulated portable Wasm actor snapshot sealed and verified across ISA boundaries.

pub(super) struct SnapshotSealInput<'a> {
    pub(super) actor_id: &'a str,
    pub(super) source_arch: super::super::types::SimNodeArch,
    pub(super) module_blake3: &'a str,
    pub(super) committed_seq: u64,
    pub(super) state_value: i64,
    pub(super) idempotency_keys: std::collections::BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub(super) struct SimPortableSnapshot {
    pub(super) actor_id: String,
    pub(super) source_arch: super::super::types::SimNodeArch,
    pub(super) module_blake3: String,
    pub(super) committed_seq: u64,
    pub(super) linear_memory_le: Vec<u8>,
    pub(super) linear_memory_blake3: String,
    pub(super) idempotency_keys: std::collections::BTreeSet<String>,
    pub(super) snapshot_digest: String,
}

impl SimPortableSnapshot {
    pub(super) fn seal(input: SnapshotSealInput<'_>) -> Self {
        let mut mem = Vec::with_capacity(32);
        mem.extend_from_slice(&input.state_value.to_le_bytes());
        mem.extend_from_slice(&input.committed_seq.to_le_bytes());
        mem.extend_from_slice(&(input.idempotency_keys.len() as u64).to_le_bytes());
        let linear_memory_blake3 = molten_preserves_shell::content_ref_from_bytes(&mem);
        let mut snap = Self {
            actor_id: input.actor_id.to_string(),
            source_arch: input.source_arch,
            module_blake3: input.module_blake3.to_string(),
            committed_seq: input.committed_seq,
            linear_memory_le: mem,
            linear_memory_blake3,
            idempotency_keys: input.idempotency_keys,
            snapshot_digest: String::new(),
        };
        snap.snapshot_digest = snap.compute_digest();
        snap
    }

    fn compute_digest(&self) -> String {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(b"molten.wasm.portable-actor-snapshot.v1\0");
        buf.extend_from_slice(self.actor_id.as_bytes());
        buf.push(0);
        buf.extend_from_slice(self.source_arch.as_str().as_bytes());
        buf.push(0);
        buf.extend_from_slice(self.module_blake3.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&self.committed_seq.to_le_bytes());
        buf.extend_from_slice(self.linear_memory_blake3.as_bytes());
        buf.push(0);
        for key in &self.idempotency_keys {
            buf.extend_from_slice(key.as_bytes());
            buf.push(0);
        }
        molten_preserves_shell::content_ref_from_bytes(&buf)
    }

    pub(super) fn verify(&self, expected_module_blake3: &str) -> Result<i64, super::super::fault::InvariantViolation> {
        if self.module_blake3 != expected_module_blake3 {
            return Err(super::super::fault::InvariantViolation::SnapshotCorruptionDetected {
                actor_id: self.actor_id.clone(),
                expected_digest: expected_module_blake3.to_string(),
                observed_digest: self.module_blake3.clone(),
            });
        }
        let observed_mem = molten_preserves_shell::content_ref_from_bytes(&self.linear_memory_le);
        if observed_mem != self.linear_memory_blake3 {
            return Err(super::super::fault::InvariantViolation::SnapshotCorruptionDetected {
                actor_id: self.actor_id.clone(),
                expected_digest: self.linear_memory_blake3.clone(),
                observed_digest: observed_mem,
            });
        }
        let observed_digest = self.compute_digest();
        if observed_digest != self.snapshot_digest {
            return Err(super::super::fault::InvariantViolation::SnapshotCorruptionDetected {
                actor_id: self.actor_id.clone(),
                expected_digest: self.snapshot_digest.clone(),
                observed_digest,
            });
        }
        let Some(slice) = self.linear_memory_le.get(0..8) else {
            return Err(super::super::fault::InvariantViolation::SnapshotCorruptionDetected {
                actor_id: self.actor_id.clone(),
                expected_digest: self.snapshot_digest.clone(),
                observed_digest: "truncated-linear-memory".into(),
            });
        };
        let mut raw = [0u8; 8];
        raw.copy_from_slice(slice);
        Ok(i64::from_le_bytes(raw))
    }
}
