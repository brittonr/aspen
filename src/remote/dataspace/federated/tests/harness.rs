//! Deterministic multi-node `/iroh-gossip/1` mesh harness driving real `FederatedDataspaceShell`
//! instances with asymmetric partition matrices and wire-byte leak inspection.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::time::Instant;

use molten_dataspace_core::datum::RuntimeValue;
use molten_dataspace_core::federated::FederatedAssertion;
use molten_dataspace_core::federated::FederatedInterestPolicy;
use molten_dataspace_core::federated::FederatedNamespaceGrant;
use molten_dataspace_core::predicates::RecordPatternEntry;
use molten_dataspace_core::predicates::RuntimePattern;

use super::super::*;

pub(super) struct FederatedMeshHarness {
    pub(super) nodes: BTreeMap<String, FederatedDataspaceShell>,
    pub(super) key_to_node: BTreeMap<GossipPeerKey, String>,
    pub(super) blocked_links: BTreeSet<(String, String)>,
    pub(super) observed_wire_packets_for_peer: BTreeMap<String, Vec<Vec<u8>>>,
    pub(super) now: Instant,
}

impl FederatedMeshHarness {
    pub(super) fn new(node_specs: &[(&str, u8)], policy: FederatedInterestPolicy) -> Self {
        let mut built = Vec::with_capacity(node_specs.len());
        for &(name, seed) in node_specs {
            let secret = iroh::SecretKey::from_bytes(&[seed; 32]);
            let shell = FederatedDataspaceShell::new(name, secret, policy);
            built.push((shell.gossip().me(), name.to_owned(), shell));
        }
        let key_to_node: BTreeMap<GossipPeerKey, String> =
            built.iter().map(|(key, name, _)| (*key, name.clone())).collect();
        let mut nodes: BTreeMap<String, FederatedDataspaceShell> =
            built.into_iter().map(|(_, name, shell)| (name, shell)).collect();
        // Register every node's public signing key and default `service` namespace grant on every node.
        let public_keys: Vec<(String, iroh::PublicKey)> =
            nodes.iter().map(|(id, shell)| (id.clone(), shell.public_key())).collect();
        for shell in nodes.values_mut() {
            for (peer_id, pk) in &public_keys {
                shell.register_peer_key(peer_id.clone(), *pk);
                shell.admit_peer_grant(FederatedNamespaceGrant::scoped(
                    peer_id.clone(),
                    format!("cap:{peer_id}:service"),
                    1,
                    1_000,
                    vec!["service".into()],
                ));
            }
        }
        Self {
            nodes,
            key_to_node,
            blocked_links: BTreeSet::new(),
            observed_wire_packets_for_peer: BTreeMap::new(),
            now: Instant::now(),
        }
    }

    pub(super) fn connect_all(&mut self) {
        let keys: Vec<(String, GossipPeerKey)> =
            self.nodes.iter().map(|(id, s)| (id.clone(), s.gossip().me())).collect();
        let mut pending = VecDeque::new();
        for (id, _) in &keys {
            let bootstrap: Vec<GossipPeerKey> = keys.iter().filter(|(other, _)| other != id).map(|(_, k)| *k).collect();
            let actions = self.nodes.get_mut(id).expect("node exists").gossip_mut().join(bootstrap, self.now);
            for act in actions {
                pending.push_back((id.clone(), act));
            }
        }
        self.pump_gossip(pending);
    }

    pub(super) fn partition_pair(&mut self, a: &str, b: &str) {
        self.blocked_links.insert((a.to_owned(), b.to_owned()));
        self.blocked_links.insert((b.to_owned(), a.to_owned()));
    }

    pub(super) fn heal_pair(&mut self, a: &str, b: &str) {
        self.blocked_links.remove(&(a.to_owned(), b.to_owned()));
        self.blocked_links.remove(&(b.to_owned(), a.to_owned()));
    }

    pub(super) fn pump_gossip(&mut self, mut queue: VecDeque<(String, GossipOutboundAction)>) {
        let mut budget = 2_048usize;
        while let Some((sender_id, action)) = queue.pop_front() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            match action {
                GossipOutboundAction::SendWireMessage { to, message } => {
                    let Some(target_id) = self.key_to_node.get(&to).cloned() else {
                        continue;
                    };
                    if self.blocked_links.contains(&(sender_id.clone(), target_id.clone())) {
                        continue;
                    }
                    // Record serialized wire bytes received by `target_id` for plaintext-leak auditing.
                    let wire_bytes = serde_json::to_vec(&message).expect("serialize gossip message");
                    self.observed_wire_packets_for_peer.entry(target_id.clone()).or_default().push(wire_bytes);
                    let from_key = peer_key_for_node(&sender_id);
                    let next = self.nodes.get_mut(&target_id).expect("target exists").gossip_mut().handle_inbound(
                        GossipInboundAction::RecvWireMessage {
                            from: from_key,
                            message,
                        },
                        self.now,
                    );
                    for out in next {
                        queue.push_back((target_id.clone(), out));
                    }
                }
                GossipOutboundAction::DeliverFrame { payload_bytes, .. } => {
                    if let Ok(frame) = decode_frame(&payload_bytes) {
                        self.nodes
                            .get_mut(&sender_id)
                            .expect("node exists")
                            .handle_frame(frame)
                            .expect("handle delivered gossip frame");
                    }
                }
                GossipOutboundAction::ScheduleTimer { .. }
                | GossipOutboundAction::DisconnectPeer(_)
                | GossipOutboundAction::NeighborUp(_)
                | GossipOutboundAction::NeighborDown(_) => {}
            }
        }
    }

    /// Runs signed-digest + range-bisection anti-entropy frames directly between two reachable
    /// peers.
    pub(super) fn run_anti_entropy_pair(&mut self, initiator: &str, responder: &str) {
        let mut queue: VecDeque<(String, FederatedGossipFrame)> = VecDeque::new();
        let digest_a = self.nodes.get(initiator).expect("initiator").signed_digest_frame();
        let digest_b = self.nodes.get(responder).expect("responder").signed_digest_frame();
        queue.push_back((responder.to_owned(), digest_a));
        queue.push_back((initiator.to_owned(), digest_b));
        let mut budget = 128usize;
        while let Some((target, frame)) = queue.pop_front() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let actions = self
                .nodes
                .get_mut(&target)
                .expect("target exists")
                .handle_frame(frame)
                .expect("valid anti-entropy frame");
            for action in actions {
                if let FederatedShellAction::AntiEntropyReply { to_node, frame: reply } = action {
                    queue.push_back((to_node, *reply));
                }
            }
        }
    }
}

pub(super) fn service_value(name: &str, state: &str) -> RuntimeValue {
    RuntimeValue::new(molten_preserves_core::build::record("service", vec![
        molten_preserves_core::build::string(name),
        molten_preserves_core::build::string(state),
    ]))
}

pub(super) fn service_pattern(name: &str) -> RuntimeValue {
    let pattern = RuntimePattern::record("service", vec![
        RecordPatternEntry {
            position: 0,
            pattern: Box::new(RuntimePattern::exact(RuntimeValue::string(name))),
        },
        RecordPatternEntry {
            position: 1,
            pattern: Box::new(RuntimePattern::wildcard("state")),
        },
    ]);
    RuntimeValue::new(pattern.to_value())
}

pub(super) fn make_assertion(
    node: &str,
    facet: &str,
    generation: u64,
    expires_tick: u64,
    value: RuntimeValue,
) -> FederatedAssertion {
    FederatedAssertion {
        origin_node: node.to_owned(),
        facet_id: facet.to_owned(),
        lease_epoch: generation,
        lease_expires_tick: expires_tick,
        capability_id: Some(format!("cap:{node}:service")),
        value,
    }
}
