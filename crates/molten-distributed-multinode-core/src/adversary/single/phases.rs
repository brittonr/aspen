//! Single-ISA chaos scenario phases and public campaign entrypoints.

impl super::runner::ChaosSim {
    pub(super) fn run_all_phases(&mut self) -> (bool, bool) {
        // Phase 1: Node B owns actor at epoch 1 under asymmetric partition + packet chaos.
        self.record_trace("place-actor", 1, 1, 0, 0);
        let initial_writes = 3 + self.rng.next_range(3);
        // Inject an asymmetric partition from current owner (node-b) to one follower (node-a)
        // so active replication packets hit the asymmetric link drop while remaining peers keep quorum.
        let asym_from = 1;
        let asym_to = 0;
        self.network.block_link(asym_from, asym_to, &mut self.stats);

        for i in 0..initial_writes {
            let delta = (self.rng.next_range(17) as i64) + 1;
            let cmd = format!("b1-cmd-{i}");
            let _ = self.commit_on_owner(1, 1, cmd, delta);
        }

        // SIGKILL + dirty restart a non-owner voter (node-a) mid-flight.
        self.nodes[0].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        self.record_trace("sigkill-crash", 0, 1, self.next_seq, 0);
        self.tick = self.tick.saturating_add(2);
        self.nodes[0].restart(true);
        self.record_trace("dirty-restart", 0, 1, self.next_seq, self.nodes[0].durable.current_value(Self::actor_id()));

        // Compact durable snapshot on surviving peers so disk-loss recovery exercises snapshot + trailing
        // log.
        for idx in 0..self.nodes.len() {
            if self.nodes[idx].alive {
                self.nodes[idx].durable.compact_snapshot(Self::actor_id());
            }
        }
        self.network.clear_links_for(asym_from);

        // Phase 2: Crash + isolate Node B, wait for lease expiry, failover B -> C (epoch 2).
        self.network.block_link(1, 2, &mut self.stats);
        self.nodes[1].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        self.record_trace("node-b-sigkill", 1, 1, self.next_seq, 0);

        if self.tick < self.lease.expires_at {
            self.tick = self.lease.expires_at;
        }
        self.catch_up_node_from_quorum(2);
        self.lease = super::super::journal::SimLease {
            owner: 2, // node-c
            epoch: 2,
            expires_at: self.tick.saturating_add(self.config.lease_ticks),
        };
        let c_val = self.nodes[2].durable.current_value(Self::actor_id());
        self.record_ownership(2, 2);
        self.record_trace("failover-b-to-c", 2, 2, self.next_seq, c_val);

        // Negative probe: inject split-brain if explicitly requested by oracle test.
        if self.config.probe == super::super::types::ChaosFaultProbe::InjectSplitBrain {
            self.record_ownership(1, 1);
        }

        let failover_writes = 3 + self.rng.next_range(3);
        for i in 0..failover_writes {
            let delta = (self.rng.next_range(23) as i64) + 1;
            let cmd = format!("c2-cmd-{i}");
            let _ = self.commit_on_owner(2, 2, cmd, delta);
        }

        // Phase 3: Bring Node B back cleanly (stale epoch 1 still rejected), then wipe 1 voter's
        // disk completely mid-flight (single-member-disk-loss) while N-1 healthy voters keep quorum.
        self.network.clear_links_for(1);
        self.nodes[1].restart(false);
        self.catch_up_node_from_quorum(1);
        let is_stale_ok = self.commit_on_owner(1, 1, "stale-b-cmd".into(), 999);
        let _ = is_stale_ok;

        let victim_idx = if self.nodes.len() == 5 {
            if self.rng.next_range(2) == 0 { 3 } else { 4 } // node-d or node-e
        } else {
            0 // node-a
        };
        self.nodes[victim_idx].sigkill();
        self.nodes[victim_idx].durable.wipe();
        self.record_trace("disk-loss-wiped", victim_idx, 2, self.next_seq, 0);

        // Commit 2 writes while victim is offline with a completely wiped disk (N-1 >= quorum).
        for i in 0..2 {
            let delta = (self.rng.next_range(11) as i64) + 1;
            let cmd = format!("post-wipe-cmd-{i}");
            let _ = self.commit_on_owner(2, 2, cmd, delta);
        }

        // Victim rejoins with empty disk and rebuilds strictly from leader's snapshot + trailing log.
        self.network.clear_links_for(victim_idx);
        self.nodes[victim_idx].restart(false);
        let donor = self.nodes[2].durable.clone();
        self.nodes[victim_idx].durable.install_snapshot_and_log(&donor);
        let rebuilt_val = self.nodes[victim_idx].durable.current_value(Self::actor_id());
        let expected_val = self.nodes[2].durable.current_value(Self::actor_id());
        let is_disk_loss_recovered =
            rebuilt_val == expected_val && self.nodes[victim_idx].durable.last_seq() == self.next_seq;
        if is_disk_loss_recovered {
            self.stats.disk_loss_recoveries = self.stats.disk_loss_recoveries.saturating_add(1);
        }
        self.record_trace("disk-loss-rebuilt", victim_idx, 2, self.next_seq, rebuilt_val);

        // Phase 4: Graceful drain/failback C -> B (epoch 3), with zero duplicate side effects.
        self.catch_up_node_from_quorum(1);

        self.tick = self.tick.saturating_add(1);
        self.lease = super::super::journal::SimLease {
            owner: 1, // node-b
            epoch: 3,
            expires_at: self.tick.saturating_add(self.config.lease_ticks),
        };
        let b_val = self.nodes[1].durable.current_value(Self::actor_id());
        self.record_ownership(1, 3);
        self.record_trace("failback-c-to-b", 1, 3, self.next_seq, b_val);

        // Resend an already-committed command to verify zero duplicate side effects after failback.
        let _ = self.commit_on_owner(1, 3, "c2-cmd-0".into(), 100);

        let failback_writes = 2 + self.rng.next_range(3);
        for i in 0..failback_writes {
            let delta = (self.rng.next_range(19) as i64) + 1;
            let cmd = format!("b3-cmd-{i}");
            let _ = self.commit_on_owner(1, 3, cmd, delta);
        }

        // Synchronize all healthy peers so every voter reflects final durable state.
        for idx in 0..self.nodes.len() {
            if idx != 1 && self.nodes[idx].alive {
                self.catch_up_node_from_quorum(idx);
            }
        }

        // Negative probe: inject lost committed write if requested.
        if self.config.probe == super::super::types::ChaosFaultProbe::InjectLostCommittedWrite
            && let Some(last) = self.nodes[1].durable.log.pop()
        {
            self.nodes[1].durable.applied_commands.remove(&last.command_id);
        }

        // Phase 5: Capability gate check (undeclared effect must be rejected).
        let requested_effect = "ambient.raw_exec";
        let is_permitted = self.nodes[1].allowed_effects.contains(requested_effect)
            || self.config.probe == super::super::types::ChaosFaultProbe::InjectUnauthorizedEffectBypass;
        if is_permitted {
            self.unauthorized_effect_admitted = Some(requested_effect.to_string());
        } else {
            self.record_trace("unauthorized-effect-denied", 1, 3, self.next_seq, 0);
        }

        let is_b_to_c_to_b_completed = self.lease.owner == 1 && self.lease.epoch == 3;
        (is_disk_loss_recovered, is_b_to_c_to_b_completed)
    }
}

/// Executes a single seeded multi-node deterministic chaos simulation and verifies all safety
/// oracles.
pub fn run_chaos_seed(
    config: super::super::types::ChaosRunConfig,
) -> Result<super::super::types::ChaosSeedReport, super::super::fault::ChaosHarnessError> {
    if config.lease_ticks == 0 {
        return Err(super::super::fault::ChaosHarnessError::InvalidLeaseTicks);
    }
    let repro_token = super::super::types::format_repro_token(config.seed);
    let mut sim = super::runner::ChaosSim::new(config);
    let (disk_loss_recovered, b_to_c_to_b_completed) = sim.run_all_phases();
    sim.verify_invariants(disk_loss_recovered, b_to_c_to_b_completed).map_err(|violation| {
        super::super::fault::ChaosHarnessError::InvariantFailed {
            repro_token: repro_token.clone(),
            violation: Box::new(violation),
        }
    })?;
    let trace_digest = sim.compute_trace_digest();
    let final_actor_state = sim.nodes[sim.lease.owner].durable.current_value(super::runner::ChaosSim::actor_id());
    Ok(super::super::types::ChaosSeedReport {
        seed: config.seed,
        repro_token,
        cluster_size: config.cluster_size,
        committed_writes: sim.acked_writes.len(),
        final_actor_state,
        final_owner: sim.nodes[sim.lease.owner].name.clone(),
        final_epoch: sim.lease.epoch,
        single_member_disk_loss_recovered: disk_loss_recovered,
        b_to_c_to_b_completed,
        stats: sim.stats,
        trace_digest,
        event_count: sim.trace.len(),
    })
}

/// Runs `config` twice and asserts byte-identical canonical trace BLAKE3 digests.
pub fn verify_seed_determinism(
    config: super::super::types::ChaosRunConfig,
) -> Result<super::super::types::ChaosSeedReport, super::super::fault::ChaosHarnessError> {
    let first = run_chaos_seed(config)?;
    let second = run_chaos_seed(config)?;
    if first.trace_digest != second.trace_digest || first.final_actor_state != second.final_actor_state {
        return Err(super::super::fault::ChaosHarnessError::DeterminismDivergence {
            repro_token: first.repro_token,
            first_digest: first.trace_digest,
            second_digest: second.trace_digest,
        });
    }
    Ok(first)
}

/// Executes a qualification campaign over `seed_count` consecutive seeds starting at `seed_start`.
pub fn run_qualification_campaign(
    cluster_size: super::super::types::ClusterSize,
    seed_start: u64,
    seed_count: u64,
) -> Result<super::super::types::ChaosCampaignReport, super::super::fault::ChaosHarnessError> {
    let mut total_writes = 0usize;
    let mut total_disk_loss = 0u64;
    let mut total_b_c_b = 0usize;
    let seed_cap = usize::try_from(seed_count)
        .map_err(|_| super::super::fault::ChaosHarnessError::InvalidSeedCount(seed_count))?;
    let mut digest_accumulator = Vec::with_capacity(seed_cap.saturating_mul(72));
    digest_accumulator.extend_from_slice(b"aspen.chaos-campaign.v1\0");

    for offset in 0..seed_count {
        let seed = seed_start.wrapping_add(offset);
        let report = run_chaos_seed(super::super::types::ChaosRunConfig::standard(seed, cluster_size))?;
        total_writes = total_writes.saturating_add(report.committed_writes);
        total_disk_loss = total_disk_loss.saturating_add(report.stats.disk_loss_recoveries);
        if report.b_to_c_to_b_completed {
            total_b_c_b = total_b_c_b.saturating_add(1);
        }
        digest_accumulator.extend_from_slice(report.trace_digest.as_bytes());
        digest_accumulator.push(b'\n');
    }

    Ok(super::super::types::ChaosCampaignReport {
        cluster_size,
        seeds_executed: seed_count,
        total_committed_writes: total_writes,
        total_disk_loss_recoveries: total_disk_loss,
        total_failovers_b_c_b: total_b_c_b,
        aggregate_trace_digest: molten_preserves_shell::content_ref_from_bytes(&digest_accumulator),
    })
}
