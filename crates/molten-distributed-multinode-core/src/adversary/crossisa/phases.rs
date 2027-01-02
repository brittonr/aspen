//! Heterogeneous 5-node cross-ISA chaos phases, oracle verification, and public entrypoints.

pub(super) struct InvariantMilestones {
    pub(super) has_disk_loss_recovered: bool,
    pub(super) has_x86_to_arm_to_x86: bool,
}

impl super::runner::CrossIsaChaosSim {
    pub(super) fn run_all_phases(&mut self) -> (bool, bool) {
        self.run_phase1_x86_and_sigkill();
        if !self.run_phase2_migrate_to_arm() {
            return (false, false);
        }
        let is_disk_loss_recovered = self.run_phase3_disk_loss_recovery();
        let is_x86_to_arm_to_x86 = self.run_phase4_migrate_back_to_x86();
        (is_disk_loss_recovered, is_x86_to_arm_to_x86)
    }

    fn run_phase1_x86_and_sigkill(&mut self) {
        // Phase 1: aspen1 (x86_64-linux, idx 1) owns actor at epoch 1 under asymmetric partition + SIGKILL.
        self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
            tick: self.tick,
            kind: "place-actor-x86",
            node: &self.nodes[1].name,
            actor_id: Self::actor_id(),
            epoch: 1,
            seq: 0,
            state_value: 0,
        }));
        self.network.block_link(super::super::fabric::DirectedLink { from: 1, to: 0 }, &mut self.stats);
        let p1_writes = u64::saturating_add(3, self.rng.next_range(3));
        for i in 0..p1_writes {
            let delta = (self.rng.next_range(19) as i64) + 1;
            let _ = self.commit_on_owner(1, 1, format!("x86-e1-cmd-{i}"), delta, false);
        }

        // SIGKILL + dirty restart britton-desktop (idx 0) mid-flight.
        self.nodes[0].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
            tick: self.tick,
            kind: "sigkill-crash",
            node: &self.nodes[0].name,
            actor_id: Self::actor_id(),
            epoch: 1,
            seq: self.next_seq,
            state_value: 0,
        }));
        self.tick = self.tick.saturating_add(2);
        self.nodes[0].restart(true);
        for idx in 0..self.nodes.len() {
            if self.nodes[idx].alive {
                self.nodes[idx].durable.compact_snapshot(Self::actor_id());
            }
        }
        self.network.clear_links_for(1);
        debug_assert!(self.nodes[0].alive);
        debug_assert!(self.stats.sigkill_crashes >= 1);
    }

    fn run_phase2_migrate_to_arm(&mut self) -> bool {
        // Phase 2: Live Cross-ISA Migration x86_64-linux (aspen1) -> aarch64-linux (britton-mac-pro, idx
        // 4).
        let is_corrupt = self.config.probe == super::super::types::ChaosFaultProbe::InjectSnapshotCorruption;
        if let Err(violation) = self.migrate_portable(
            super::runner::MigrationRoute {
                source_idx: 1,
                target_idx: 4,
            },
            is_corrupt,
        ) {
            self.snapshot_corruption = Some(violation);
            return false;
        }
        if self.config.probe == super::super::types::ChaosFaultProbe::InjectSplitBrain {
            self.record_ownership(1, 1);
        }

        // Stale x86_64 owner at epoch 1 is fenced out.
        let _ = self.commit_on_owner(1, 1, "stale-x86-e1".into(), 777, false);

        // Duplicate delivery of x86_64 command onto aarch64-linux must execute ZERO duplicate side effects!
        let should_inject_double =
            self.config.probe == super::super::types::ChaosFaultProbe::InjectCrossIsaDoubleExecution;
        let _ = self.commit_on_owner(4, 2, "x86-e1-cmd-0".into(), 99, should_inject_double);

        // Commit writes on britton-mac-pro (aarch64-linux, epoch 2) under asymmetric partition to aspen3.
        self.network.block_link(super::super::fabric::DirectedLink { from: 4, to: 3 }, &mut self.stats);
        let p2_writes = u64::saturating_add(3, self.rng.next_range(3));
        for i in 0..p2_writes {
            let delta = (self.rng.next_range(23) as i64) + 1;
            let _ = self.commit_on_owner(4, 2, format!("arm-e2-cmd-{i}"), delta, false);
        }
        debug_assert_eq!(self.lease.owner, 4);
        debug_assert_eq!(self.lease.epoch, 2);
        true
    }

    fn run_phase3_disk_loss_recovery(&mut self) -> bool {
        // Phase 3: SIGKILL + single-member-disk-loss on an x86_64 voter while aarch64-linux leads.
        let victim_idx = if self.rng.next_range(2) == 0 { 2 } else { 3 }; // aspen2 or aspen3
        self.nodes[victim_idx].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        self.nodes[victim_idx].durable.wipe();
        self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
            tick: self.tick,
            kind: "disk-loss-wiped",
            node: &self.nodes[victim_idx].name,
            actor_id: Self::actor_id(),
            epoch: 2,
            seq: self.next_seq,
            state_value: 0,
        }));

        for i in 0..2 {
            let delta = (self.rng.next_range(13) as i64) + 1;
            let _ = self.commit_on_owner(4, 2, format!("arm-post-wipe-{i}"), delta, false);
        }

        self.network.clear_links_for(victim_idx);
        self.network.clear_links_for(4);
        self.nodes[victim_idx].restart(false);
        let donor = self.nodes[4].durable.clone();
        self.nodes[victim_idx].durable.install_snapshot_and_log(&donor);
        let rebuilt_val = self.nodes[victim_idx].durable.current_value(Self::actor_id());
        let expected_val = self.nodes[4].durable.current_value(Self::actor_id());
        let is_disk_loss_recovered =
            rebuilt_val == expected_val && self.nodes[victim_idx].durable.last_seq() == self.next_seq;
        if is_disk_loss_recovered {
            self.stats.disk_loss_recoveries = self.stats.disk_loss_recoveries.saturating_add(1);
        }
        self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
            tick: self.tick,
            kind: "disk-loss-rebuilt",
            node: &self.nodes[victim_idx].name,
            actor_id: Self::actor_id(),
            epoch: 2,
            seq: self.next_seq,
            state_value: rebuilt_val,
        }));
        debug_assert!(self.nodes[victim_idx].alive);
        debug_assert!(victim_idx == 2 || victim_idx == 3);
        is_disk_loss_recovered
    }

    fn run_phase4_migrate_back_to_x86(&mut self) -> bool {
        // Phase 4: Live Cross-ISA Migration back aarch64-linux (britton-mac-pro, idx 4) -> x86_64-linux
        // (aspen2, idx 2).
        if let Err(violation) = self.migrate_portable(
            super::runner::MigrationRoute {
                source_idx: 4,
                target_idx: 2,
            },
            false,
        ) {
            self.snapshot_corruption = Some(violation);
            return false;
        }

        // SIGKILL + restart britton-mac-pro; stale epoch 2 write is rejected.
        self.nodes[4].sigkill();
        self.stats.sigkill_crashes = self.stats.sigkill_crashes.saturating_add(1);
        self.tick = self.tick.saturating_add(1);
        self.nodes[4].restart(false);
        let _ = self.commit_on_owner(4, 2, "stale-arm-e2".into(), 555, false);

        // Duplicate delivery of aarch64-committed command onto x86_64-linux deduplicates cleanly.
        let _ = self.commit_on_owner(2, 3, "arm-e2-cmd-0".into(), 42, false);

        let p4_writes = u64::saturating_add(2, self.rng.next_range(3));
        for i in 0..p4_writes {
            let delta = (self.rng.next_range(17) as i64) + 1;
            let _ = self.commit_on_owner(2, 3, format!("x86-e3-cmd-{i}"), delta, false);
        }

        for idx in 0..self.nodes.len() {
            if idx != 2 && self.nodes[idx].alive {
                self.catch_up_node_from_quorum(idx);
            }
        }

        if self.config.probe == super::super::types::ChaosFaultProbe::InjectLostCommittedWrite
            && let Some(last) = self.nodes[2].durable.log.pop()
        {
            self.nodes[2].durable.applied_commands.remove(&last.command_id);
        }

        let requested_effect = "ambient.raw_exec";
        let is_permitted = self.nodes[2].allowed_effects.contains(requested_effect)
            || self.config.probe == super::super::types::ChaosFaultProbe::InjectUnauthorizedEffectBypass;
        if is_permitted {
            self.unauthorized_effect_admitted = Some(requested_effect.to_string());
        } else {
            self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
                tick: self.tick,
                kind: "unauthorized-effect-denied",
                node: &self.nodes[2].name,
                actor_id: Self::actor_id(),
                epoch: 3,
                seq: self.next_seq,
                state_value: 0,
            }));
        }

        debug_assert!(self.nodes[4].alive);
        debug_assert_eq!(self.lease.owner, 2);
        self.migrations.len() == 2
            && self.migrations[0].from_arch == super::super::types::SimNodeArch::X86_64Linux
            && self.migrations[0].to_arch == super::super::types::SimNodeArch::Aarch64Linux
            && self.migrations[1].from_arch == super::super::types::SimNodeArch::Aarch64Linux
            && self.migrations[1].to_arch == super::super::types::SimNodeArch::X86_64Linux
            && self.lease.owner == 2
            && self.lease.epoch == 3
    }

    pub(super) fn verify_invariants(
        &self,
        milestones: InvariantMilestones,
    ) -> Result<(), super::super::fault::InvariantViolation> {
        if let Some(violation) = &self.snapshot_corruption {
            return Err(violation.clone());
        }
        super::super::oracle::verify_unique_side_effects(Self::actor_id(), &self.side_effect_ledger)?;
        if !milestones.has_disk_loss_recovered {
            return Err(super::super::fault::InvariantViolation::MissingMandatoryMilestone("single-member-disk-loss"));
        }
        if !milestones.has_x86_to_arm_to_x86 {
            return Err(super::super::fault::InvariantViolation::MissingMandatoryMilestone(
                "x86-to-arm-to-x86-migration",
            ));
        }
        super::super::oracle::verify_ownership_monotonicity(&self.ownership_log)?;
        super::super::oracle::verify_peer_linearizability(Self::actor_id(), &self.acked_writes, &self.nodes)?;
        if let Some(effect_id) = &self.unauthorized_effect_admitted {
            return Err(super::super::fault::InvariantViolation::UnauthorizedEffectBypass {
                actor_id: Self::actor_id().to_string(),
                effect_id: effect_id.clone(),
            });
        }
        debug_assert!(milestones.has_disk_loss_recovered);
        debug_assert!(milestones.has_x86_to_arm_to_x86);
        Ok(())
    }

    pub(super) fn compute_trace_digest(&self) -> String {
        let mut prefix = Vec::with_capacity(self.migrations.len().saturating_mul(96).saturating_add(48));
        prefix.extend_from_slice(b"aspen.cross-isa-chaos-trace.v1\0");
        prefix.extend_from_slice(&self.config.seed.to_le_bytes());
        for hop in &self.migrations {
            prefix.extend_from_slice(hop.from_node.as_bytes());
            prefix.push(0);
            prefix.extend_from_slice(hop.from_arch.as_str().as_bytes());
            prefix.push(0);
            prefix.extend_from_slice(hop.to_node.as_bytes());
            prefix.push(0);
            prefix.extend_from_slice(hop.to_arch.as_str().as_bytes());
            prefix.push(0);
            prefix.extend_from_slice(hop.snapshot_digest.as_bytes());
            prefix.push(0);
        }
        super::super::oracle::hash_trace_with_prefix(&prefix, &self.trace)
    }
}
