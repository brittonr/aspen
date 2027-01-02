//! Simulated unreliable wire network and quorum replication helper.

#[derive(Clone, Debug)]
pub(super) struct WirePacket {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) send_tick: u64,
    pub(super) deliver_tick: u64,
    pub(super) entry: super::journal::ReplicatedEntry,
}

pub(super) struct SendRequest {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) now_tick: u64,
    pub(super) entry: super::journal::ReplicatedEntry,
}

#[derive(Default)]
pub(super) struct SimNetwork {
    pub(super) asymmetric_blocks: std::collections::BTreeSet<(usize, usize)>,
    in_flight: std::collections::BTreeMap<u64, Vec<WirePacket>>,
    last_sent_deliver_tick: u64,
}

pub(super) struct DirectedLink {
    pub(super) from: usize,
    pub(super) to: usize,
}

impl SimNetwork {
    pub(super) fn block_link(&mut self, link: DirectedLink, stats: &mut super::types::ChaosFaultStats) {
        if self.asymmetric_blocks.insert((link.from, link.to)) {
            stats.asymmetric_partitions = stats.asymmetric_partitions.saturating_add(1);
        }
    }

    pub(super) fn clear_links_for(&mut self, node: usize) {
        self.asymmetric_blocks.retain(|&(from, to)| from != node && to != node);
    }

    pub(super) fn send(
        &mut self,
        req: SendRequest,
        rng: &mut super::types::SplitMix64,
        stats: &mut super::types::ChaosFaultStats,
    ) {
        let SendRequest {
            from,
            to,
            now_tick,
            entry,
        } = req;
        if self.asymmetric_blocks.contains(&(from, to)) {
            stats.packets_dropped = stats.packets_dropped.saturating_add(1);
            return;
        }
        if rng.chance_percent(12) {
            stats.packets_dropped = stats.packets_dropped.saturating_add(1);
            return;
        }
        let tick_lag = u64::saturating_add(1, rng.next_range(4));
        let deliver_tick = now_tick.saturating_add(tick_lag);
        if tick_lag > 1 {
            stats.packets_delayed = stats.packets_delayed.saturating_add(1);
        }
        if deliver_tick < self.last_sent_deliver_tick {
            stats.packets_reordered = stats.packets_reordered.saturating_add(1);
        }
        self.last_sent_deliver_tick = deliver_tick;

        let packet = WirePacket {
            from,
            to,
            send_tick: now_tick,
            deliver_tick,
            entry: entry.clone(),
        };
        self.in_flight.entry(deliver_tick).or_default().push(packet);

        if rng.chance_percent(20) {
            let dup_tick = deliver_tick.saturating_add(u64::saturating_add(1, rng.next_range(2)));
            stats.packets_duplicated = stats.packets_duplicated.saturating_add(1);
            self.in_flight.entry(dup_tick).or_default().push(WirePacket {
                from,
                to,
                send_tick: now_tick,
                deliver_tick: dup_tick,
                entry,
            });
        }
        debug_assert!(deliver_tick > now_tick);
        debug_assert!(self.in_flight.contains_key(&deliver_tick));
    }

    pub(super) fn drain_due(&mut self, now_tick: u64) -> Vec<WirePacket> {
        let due_ticks: Vec<u64> = self.in_flight.range(..=now_tick).map(|(t, _)| *t).collect();
        let mut out = Vec::new();
        for t in due_ticks {
            if let Some(mut pkts) = self.in_flight.remove(&t) {
                out.append(&mut pkts);
            }
        }
        out
    }
}

pub(super) fn deliver_due_packets(network: &mut SimNetwork, nodes: &mut [super::journal::SimNode], tick: u64) {
    let packets = network.drain_due(tick);
    for pkt in packets {
        let _ = (pkt.from, pkt.send_tick, pkt.deliver_tick);
        if nodes[pkt.to].alive {
            let _ = nodes[pkt.to].durable.apply_entry(pkt.entry);
        }
    }
}

pub(super) struct ReplicationContext<'a> {
    pub(super) nodes: &'a mut [super::journal::SimNode],
    pub(super) network: &'a mut SimNetwork,
    pub(super) tick: &'a mut u64,
    pub(super) rng: &'a mut super::types::SplitMix64,
    pub(super) stats: &'a mut super::types::ChaosFaultStats,
}

/// Replicates entries from `owner_idx` across the unreliable deterministic network until `quorum`
/// alive peers durably persist `seq`, healing temporary partitions if retries are exhausted.
pub(super) fn replicate_to_quorum(ctx: &mut ReplicationContext<'_>, owner_idx: usize, seq: u64, quorum: u32) {
    for _attempt in 0..8 {
        for peer in 0..ctx.nodes.len() {
            if peer != owner_idx {
                let peer_last = ctx.nodes[peer].durable.last_seq();
                let owner_snap = ctx.nodes[owner_idx].durable.snapshot_seq;
                if peer_last < owner_snap
                    && ctx.nodes[peer].alive
                    && !ctx.network.asymmetric_blocks.contains(&(owner_idx, peer))
                {
                    let donor = ctx.nodes[owner_idx].durable.clone();
                    ctx.nodes[peer].durable.install_snapshot_and_log(&donor);
                } else {
                    let missing: Vec<super::journal::ReplicatedEntry> =
                        ctx.nodes[owner_idx].durable.log.iter().filter(|e| e.seq > peer_last).cloned().collect();
                    for missing_entry in missing {
                        ctx.network.send(
                            SendRequest {
                                from: owner_idx,
                                to: peer,
                                now_tick: *ctx.tick,
                                entry: missing_entry,
                            },
                            ctx.rng,
                            ctx.stats,
                        );
                    }
                }
            }
        }
        for _ in 0..5 {
            *ctx.tick = ctx.tick.saturating_add(1);
            deliver_due_packets(ctx.network, ctx.nodes, *ctx.tick);
            let mut replicated: u32 = 0;
            for node in ctx.nodes.iter() {
                if node.alive && node.durable.last_seq() >= seq {
                    replicated = replicated.saturating_add(1);
                }
            }
            if replicated >= quorum {
                return;
            }
        }
    }

    ctx.network.clear_links_for(owner_idx);
    let donor = ctx.nodes[owner_idx].durable.clone();
    for (peer, node) in ctx.nodes.iter_mut().enumerate() {
        if peer != owner_idx && node.alive {
            node.durable.install_snapshot_and_log(&donor);
        }
    }
    debug_assert!(owner_idx < ctx.nodes.len());
    debug_assert!(ctx.nodes.iter().all(|n| !n.alive || n.durable.last_seq() == donor.last_seq()));
}
