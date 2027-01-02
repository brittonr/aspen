//! Deterministic multi-node `/iroh-gossip/1` mesh harness driving real `FederatedDataspaceShell`
//! instances with asymmetric partition matrices and wire-byte leak inspection.

use super::super::*;

pub(super) struct FederatedMeshHarness {
    pub(super) nodes: std::collections::BTreeMap<String, FederatedDataspaceShell>,
    pub(super) key_to_node: std::collections::BTreeMap<GossipPeerKey, String>,
    pub(super) blocked_links: std::collections::BTreeSet<(String, String)>,
    pub(super) observed_wire_packets_for_peer: std::collections::BTreeMap<String, Vec<Vec<u8>>>,
    pub(super) now: std::time::Instant,
}

impl FederatedMeshHarness {
    pub(super) fn new(
        node_specs: &[(&str, u8)],
        policy: molten_dataspace_core::federated::FederatedInterestPolicy,
    ) -> Self {
        let mut built = Vec::with_capacity(node_specs.len());
        for &(name, seed) in node_specs {
            let secret = iroh::SecretKey::from_bytes(&[seed; 32]);
            let shell = FederatedDataspaceShell::new(name, secret, policy);
            built.push((shell.gossip().me(), name.to_owned(), shell));
        }
        let key_to_node: std::collections::BTreeMap<GossipPeerKey, String> =
            built.iter().map(|(key, name, _)| (*key, name.clone())).collect();
        let mut nodes: std::collections::BTreeMap<String, FederatedDataspaceShell> =
            built.into_iter().map(|(_, name, shell)| (name, shell)).collect();
        // Register every node's public signing key and default `service` namespace grant on every node.
        let public_keys: Vec<(String, iroh::PublicKey)> =
            nodes.iter().map(|(id, shell)| (id.clone(), shell.public_key())).collect();
        for shell in nodes.values_mut() {
            for (peer_id, pk) in &public_keys {
                shell.register_peer_key(peer_id.clone(), *pk);
                shell.admit_peer_grant(molten_dataspace_core::federated::FederatedNamespaceGrant::scoped(
                    peer_id.clone(),
                    format!("cap:{peer_id}:service"),
                    molten_dataspace_core::federated::GrantValidity {
                        grant_generation: 1,
                        expires_tick: 1_000,
                    },
                    vec!["service".into()],
                ));
            }
        }
        debug_assert_eq!(nodes.len(), node_specs.len());
        debug_assert_eq!(key_to_node.len(), nodes.len());
        Self {
            nodes,
            key_to_node,
            blocked_links: std::collections::BTreeSet::new(),
            observed_wire_packets_for_peer: std::collections::BTreeMap::new(),
            now: std::time::Instant::now(),
        }
    }

    pub(super) fn connect_all(&mut self) {
        let keys: Vec<(String, GossipPeerKey)> =
            self.nodes.iter().map(|(id, s)| (id.clone(), s.gossip().me())).collect();
        let mut pending = std::collections::VecDeque::new();
        for (id, _) in &keys {
            let bootstrap: Vec<GossipPeerKey> = keys.iter().filter(|(other, _)| other != id).map(|(_, k)| *k).collect();
            let actions = self.nodes.get_mut(id).expect("node exists").gossip_mut().join(bootstrap, self.now);
            for act in actions {
                pending.push_back((id.clone(), act));
            }
        }
        self.pump_gossip(pending);
    }

    pub(super) fn partition_pair(&mut self, pair: PeerPair<'_>) {
        self.blocked_links.insert((pair.a.to_owned(), pair.b.to_owned()));
        self.blocked_links.insert((pair.b.to_owned(), pair.a.to_owned()));
    }

    pub(super) fn heal_pair(&mut self, pair: PeerPair<'_>) {
        self.blocked_links.remove(&(pair.a.to_owned(), pair.b.to_owned()));
        self.blocked_links.remove(&(pair.b.to_owned(), pair.a.to_owned()));
    }

    pub(super) fn pump_gossip(&mut self, mut queue: std::collections::VecDeque<(String, GossipOutboundAction)>) {
        let mut budget = 2_048usize;
        debug_assert!(budget > 0);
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
        debug_assert!(budget <= 2_048);
    }

    /// Runs signed-digest + range-bisection anti-entropy frames directly between two reachable
    /// peers.
    pub(super) fn run_anti_entropy_pair(&mut self, pair: PeerPair<'_>) {
        let (initiator, responder) = (pair.a, pair.b);
        let mut queue: std::collections::VecDeque<(String, FederatedGossipFrame)> = std::collections::VecDeque::new();
        let digest_a = self.nodes.get(initiator).expect("initiator").signed_digest_frame();
        let digest_b = self.nodes.get(responder).expect("responder").signed_digest_frame();
        queue.push_back((responder.to_owned(), digest_a));
        queue.push_back((initiator.to_owned(), digest_b));
        debug_assert_eq!(queue.len(), 2);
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
        debug_assert!(budget < 128);
    }
}

pub(super) struct PeerPair<'a> {
    pub(super) a: &'a str,
    pub(super) b: &'a str,
}

pub(super) struct ServiceState<'a>(pub(super) &'a str);

pub(super) struct AssertionSpec<'a> {
    pub(super) node: &'a str,
    pub(super) facet: &'a str,
    pub(super) generation: u64,
    pub(super) expires_tick: u64,
    pub(super) value: molten_dataspace_core::datum::RuntimeValue,
}

pub(super) fn service_value(name: &str, state: ServiceState<'_>) -> molten_dataspace_core::datum::RuntimeValue {
    molten_dataspace_core::datum::RuntimeValue::new(molten_preserves_core::build::record("service", vec![
        molten_preserves_core::build::string(name),
        molten_preserves_core::build::string(state.0),
    ]))
}

pub(super) fn service_pattern(name: &str) -> molten_dataspace_core::datum::RuntimeValue {
    let pattern = molten_dataspace_core::predicates::RuntimePattern::record("service", vec![
        molten_dataspace_core::predicates::RecordPatternEntry {
            position: 0,
            pattern: Box::new(molten_dataspace_core::predicates::RuntimePattern::exact(
                molten_dataspace_core::datum::RuntimeValue::string(name),
            )),
        },
        molten_dataspace_core::predicates::RecordPatternEntry {
            position: 1,
            pattern: Box::new(molten_dataspace_core::predicates::RuntimePattern::wildcard("state")),
        },
    ]);
    molten_dataspace_core::datum::RuntimeValue::new(pattern.to_value())
}

pub(super) fn make_assertion(spec: AssertionSpec<'_>) -> molten_dataspace_core::federated::FederatedAssertion {
    molten_dataspace_core::federated::FederatedAssertion {
        origin_node: spec.node.to_owned(),
        facet_id: spec.facet.to_owned(),
        lease_epoch: spec.generation,
        lease_expires_tick: spec.expires_tick,
        capability_id: Some(format!("cap:{}:service", spec.node)),
        value: spec.value,
    }
}
