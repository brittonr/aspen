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
        debug_assert_eq!(self.module_blake3, expected_module_blake3);
        debug_assert_eq!(observed_digest, self.snapshot_digest);
        Ok(i64::from_le_bytes(raw))
    }
}

/// Executes a single seeded heterogeneous 5-node cross-ISA migration chaos simulation
/// (`britton-desktop`/`aspen1`/`aspen2`/`aspen3` `x86_64-linux` + `britton-mac-pro`
/// `aarch64-linux`).
pub fn run_cross_isa_chaos_seed(
    config: super::super::types::CrossIsaFleetConfig,
) -> Result<super::super::types::CrossIsaSeedReport, super::super::fault::ChaosHarnessError> {
    if config.lease_ticks == 0 {
        return Err(super::super::fault::ChaosHarnessError::InvalidLeaseTicks);
    }
    let repro_token = super::super::types::format_repro_token(config.seed);
    let mut sim = super::runner::CrossIsaChaosSim::new(config);
    let (has_disk_loss_recovered, has_x86_to_arm_to_x86) = sim.run_all_phases();
    sim.verify_invariants(super::phases::InvariantMilestones {
        has_disk_loss_recovered,
        has_x86_to_arm_to_x86,
    })
    .map_err(|violation| super::super::fault::ChaosHarnessError::InvariantFailed {
        repro_token: repro_token.clone(),
        violation: Box::new(violation),
    })?;
    let trace_digest = sim.compute_trace_digest();
    let final_actor_state =
        sim.nodes[sim.lease.owner].durable.current_value(super::runner::CrossIsaChaosSim::actor_id());
    debug_assert!(!trace_digest.is_empty());
    debug_assert!(!sim.trace.is_empty());
    Ok(super::super::types::CrossIsaSeedReport {
        seed: config.seed,
        repro_token,
        committed_writes: sim.acked_writes.len(),
        final_actor_state,
        final_owner: sim.nodes[sim.lease.owner].name.clone(),
        final_owner_arch: sim.node_arches[sim.lease.owner],
        final_epoch: sim.lease.epoch,
        x86_to_arm_to_x86_completed: has_x86_to_arm_to_x86,
        single_member_disk_loss_recovered: has_disk_loss_recovered,
        migrations: sim.migrations,
        stats: sim.stats,
        trace_digest,
        event_count: sim.trace.len(),
    })
}

/// Runs a cross-ISA chaos seed twice and verifies byte-identical canonical trace BLAKE3 digests.
pub fn verify_cross_isa_seed_determinism(
    config: super::super::types::CrossIsaFleetConfig,
) -> Result<super::super::types::CrossIsaSeedReport, super::super::fault::ChaosHarnessError> {
    let first = run_cross_isa_chaos_seed(config)?;
    let second = run_cross_isa_chaos_seed(config)?;
    if first.trace_digest != second.trace_digest || first.final_actor_state != second.final_actor_state {
        return Err(super::super::fault::ChaosHarnessError::DeterminismDivergence {
            repro_token: first.repro_token,
            first_digest: first.trace_digest,
            second_digest: second.trace_digest,
        });
    }
    Ok(first)
}

/// Executes a heterogeneous 5-node cross-ISA migration qualification campaign across `seeds`.
pub fn run_cross_isa_qualification_campaign(
    seeds: super::super::types::SeedRange,
) -> Result<super::super::types::CrossIsaCampaignReport, super::super::fault::ChaosHarnessError> {
    let super::super::types::SeedRange { seed_start, seed_count } = seeds;
    let mut total_writes = 0usize;
    let mut total_migrations = 0usize;
    let mut total_disk_loss = 0u64;
    let mut total_dups = 0u64;
    let mut total_stale = 0u64;
    let seed_cap = usize::try_from(seed_count)
        .map_err(|_| super::super::fault::ChaosHarnessError::InvalidSeedCount(seed_count))?;
    let mut digest_accumulator = Vec::with_capacity(seed_cap.saturating_mul(72));
    digest_accumulator.extend_from_slice(b"aspen.cross-isa-chaos-campaign.v1\0");

    for offset in 0..seed_count {
        let seed = seed_start.wrapping_add(offset);
        let report = run_cross_isa_chaos_seed(super::super::types::CrossIsaFleetConfig::standard(seed))?;
        total_writes = total_writes.saturating_add(report.committed_writes);
        total_migrations = total_migrations.saturating_add(report.migrations.len());
        total_disk_loss = total_disk_loss.saturating_add(report.stats.disk_loss_recoveries);
        total_dups = total_dups.saturating_add(report.stats.duplicate_commands_suppressed);
        total_stale = total_stale.saturating_add(report.stats.stale_epoch_rejections);
        digest_accumulator.extend_from_slice(report.trace_digest.as_bytes());
        digest_accumulator.push(b'\n');
    }

    let aggregate_trace_digest = molten_preserves_shell::content_ref_from_bytes(&digest_accumulator);
    debug_assert!(!aggregate_trace_digest.is_empty());
    debug_assert!(seed_count == 0 || total_writes > 0);
    Ok(super::super::types::CrossIsaCampaignReport {
        seeds_executed: seed_count,
        total_committed_writes: total_writes,
        total_cross_isa_migrations: total_migrations,
        total_disk_loss_recoveries: total_disk_loss,
        total_duplicate_commands_suppressed: total_dups,
        total_stale_epoch_rejections: total_stale,
        aggregate_trace_digest,
    })
}
