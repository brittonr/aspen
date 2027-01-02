//! Single-ISA chaos scenario phases and public campaign entrypoints.

impl super::runner::ChaosSim {
    pub(super) fn run_all_phases(&mut self) -> (bool, bool) {
        self.run_phase1_initial_partition();
        self.run_phase2_failover_b_to_c();
        let is_disk_loss_recovered = self.run_phase3_disk_loss_recovery();
        let is_b_to_c_to_b_completed = self.run_phase4_failback_and_probes();
        (is_disk_loss_recovered, is_b_to_c_to_b_completed)
    }

    fn run_phase1_initial_partition(&mut self) {
        // Phase 1: Node B owns actor at epoch 1 under asymmetric partition + packet chaos.
        self.record_trace("place-actor", 1, super::runner::TraceCursor { epoch: 1, seq: 0 }, 0);
        let initial_writes = u64::saturating_add(3, self.rng.next_range(3));
        let asym_from = 1;
        let asym_to = 0;
        self.network.block_link(
            super::super::fabric::DirectedLink {
                from: asym_from,
                to: asym_to,
            },
            &mut self.stats,
        );

        for i in 0..initial_writes {
            let delta = (self.rng.next_range(17) as i64) + 1;
            let _ = self.commit_on_owner(1, 1, format!("b1-cmd-{i}"), delta);
        }

        // SIGKILL + dirty restart a non-owner voter (node-a) mid-flight.
        self.nodes[0].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        let cursor = super::runner::TraceCursor {
            epoch: 1,
            seq: self.next_seq,
        };
        self.record_trace("sigkill-crash", 0, cursor, 0);
        self.tick = self.tick.saturating_add(2);
        self.nodes[0].restart(true);
        let cursor = super::runner::TraceCursor {
            epoch: 1,
            seq: self.next_seq,
        };
        self.record_trace("dirty-restart", 0, cursor, self.nodes[0].durable.current_value(Self::actor_id()));

        for idx in 0..self.nodes.len() {
            if self.nodes[idx].alive {
                self.nodes[idx].durable.compact_snapshot(Self::actor_id());
            }
        }
        self.network.clear_links_for(asym_from);
        debug_assert!(self.nodes[0].alive);
        debug_assert!(self.stats.sigkill_crashes >= 1);
    }

    fn run_phase2_failover_b_to_c(&mut self) {
        // Phase 2: Crash + isolate Node B, wait for lease expiry, failover B -> C (epoch 2).
        self.network.block_link(super::super::fabric::DirectedLink { from: 1, to: 2 }, &mut self.stats);
        self.nodes[1].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        let cursor = super::runner::TraceCursor {
            epoch: 1,
            seq: self.next_seq,
        };
        self.record_trace("node-b-sigkill", 1, cursor, 0);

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
        let cursor = super::runner::TraceCursor {
            epoch: 2,
            seq: self.next_seq,
        };
        self.record_trace("failover-b-to-c", 2, cursor, c_val);

        if self.config.probe == super::super::types::ChaosFaultProbe::InjectSplitBrain {
            self.record_ownership(1, 1);
        }

        let failover_writes = u64::saturating_add(3, self.rng.next_range(3));
        for i in 0..failover_writes {
            let delta = (self.rng.next_range(23) as i64) + 1;
            let _ = self.commit_on_owner(2, 2, format!("c2-cmd-{i}"), delta);
        }
        debug_assert_eq!(self.lease.owner, 2);
        debug_assert_eq!(self.lease.epoch, 2);
    }

    fn run_phase3_disk_loss_recovery(&mut self) -> bool {
        // Phase 3: Bring Node B back cleanly, then wipe 1 voter's disk mid-flight while N-1 keep quorum.
        self.network.clear_links_for(1);
        self.nodes[1].restart(false);
        self.catch_up_node_from_quorum(1);
        let _ = self.commit_on_owner(1, 1, "stale-b-cmd".into(), 999);

        let victim_idx = if self.nodes.len() == 5 {
            if self.rng.next_range(2) == 0 { 3 } else { 4 }
        } else {
            0
        };
        self.nodes[victim_idx].sigkill();
        self.nodes[victim_idx].durable.wipe();
        let cursor = super::runner::TraceCursor {
            epoch: 2,
            seq: self.next_seq,
        };
        self.record_trace("disk-loss-wiped", victim_idx, cursor, 0);

        for i in 0..2 {
            let delta = (self.rng.next_range(11) as i64) + 1;
            let _ = self.commit_on_owner(2, 2, format!("post-wipe-cmd-{i}"), delta);
        }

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
        let cursor = super::runner::TraceCursor {
            epoch: 2,
            seq: self.next_seq,
        };
        self.record_trace("disk-loss-rebuilt", victim_idx, cursor, rebuilt_val);
        debug_assert!(self.nodes[victim_idx].alive);
        debug_assert!(victim_idx < self.nodes.len());
        is_disk_loss_recovered
    }

    fn run_phase4_failback_and_probes(&mut self) -> bool {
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
        let cursor = super::runner::TraceCursor {
            epoch: 3,
            seq: self.next_seq,
        };
        self.record_trace("failback-c-to-b", 1, cursor, b_val);

        let _ = self.commit_on_owner(1, 3, "c2-cmd-0".into(), 100);

        let failback_writes = u64::saturating_add(2, self.rng.next_range(3));
        for i in 0..failback_writes {
            let delta = (self.rng.next_range(19) as i64) + 1;
            let _ = self.commit_on_owner(1, 3, format!("b3-cmd-{i}"), delta);
        }

        for idx in 0..self.nodes.len() {
            if idx != 1 && self.nodes[idx].alive {
                self.catch_up_node_from_quorum(idx);
            }
        }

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
            let cursor = super::runner::TraceCursor {
                epoch: 3,
                seq: self.next_seq,
            };
            self.record_trace("unauthorized-effect-denied", 1, cursor, 0);
        }

        debug_assert_eq!(self.lease.owner, 1);
        debug_assert_eq!(self.lease.epoch, 3);
        self.lease.owner == 1 && self.lease.epoch == 3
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
    let (has_disk_loss_recovered, has_b_to_c_to_b_completed) = sim.run_all_phases();
    sim.verify_invariants(super::runner::ChaosMilestones {
        has_disk_loss_recovered,
        has_b_to_c_to_b_completed,
    })
    .map_err(|violation| super::super::fault::ChaosHarnessError::InvariantFailed {
        repro_token: repro_token.clone(),
        violation: Box::new(violation),
    })?;
    let trace_digest = sim.compute_trace_digest();
    let final_actor_state = sim.nodes[sim.lease.owner].durable.current_value(super::runner::ChaosSim::actor_id());
    debug_assert!(!trace_digest.is_empty());
    debug_assert!(!sim.trace.is_empty());
    Ok(super::super::types::ChaosSeedReport {
        seed: config.seed,
        repro_token,
        cluster_size: config.cluster_size,
        committed_writes: sim.acked_writes.len(),
        final_actor_state,
        final_owner: sim.nodes[sim.lease.owner].name.clone(),
        final_epoch: sim.lease.epoch,
        single_member_disk_loss_recovered: has_disk_loss_recovered,
        b_to_c_to_b_completed: has_b_to_c_to_b_completed,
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

/// Executes a qualification campaign over `seeds.seed_count` consecutive seeds starting at
/// `seeds.seed_start`.
pub fn run_qualification_campaign(
    cluster_size: super::super::types::ClusterSize,
    seeds: super::super::types::SeedRange,
) -> Result<super::super::types::ChaosCampaignReport, super::super::fault::ChaosHarnessError> {
    let super::super::types::SeedRange { seed_start, seed_count } = seeds;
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

    let aggregate_trace_digest = molten_preserves_shell::content_ref_from_bytes(&digest_accumulator);
    debug_assert!(!aggregate_trace_digest.is_empty());
    debug_assert!(seed_count == 0 || total_writes > 0);
    Ok(super::super::types::ChaosCampaignReport {
        cluster_size,
        seeds_executed: seed_count,
        total_committed_writes: total_writes,
        total_disk_loss_recoveries: total_disk_loss,
        total_failovers_b_c_b: total_b_c_b,
        aggregate_trace_digest,
    })
}
