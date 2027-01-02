//! The three-node recipe cohort: claimed loopback ports, a test operator, a shared client key,
//! and the node daemon's explicit fixture source binding. The recipe materializes every node's
//! configuration and unsigned grant; the harness only varies documented per-node operator choices.

#![cfg(test)]

pub(in super::super) const NODES: [&str; 3] = ["node-a", "node-b", "node-c"];
pub(in super::super) const RUN_ID: &str = "reliability-harness";
pub(in super::super) const CLIENT_PROCESS: &str = "client";
pub(in super::super) const OBJECT_KEY: &str = "registry";
pub(in super::super) const CLIENT_SECRET: [u8; 32] = [42; 32];
pub(in super::super) const TRANSPORT_KEY_FILE: &str = "transport-key.json";
/// Register values the workload admits; every write names one of them.
pub(in super::super) const VALUES: [i64; 2] = [1, 2];
/// The node daemon status shell's current health receipt.
const HEALTH_PATH: &str = "health-receipt.preserves";
const OPERATOR_SECRET: [u8; 32] = [41; 32];
/// Derives each node's transport key from its claimed endpoint. Every cluster otherwise shares the
/// node ids and group binding, so a peer reached at another cluster's address must fail transport
/// authentication rather than join that cluster's Raft rounds.
const TRANSPORT_KEY_CONTEXT: &str = "molten reliability harness 2026-11-29 node transport key";
const PROBE_SECRET_BASE: u8 = 60;
/// Grants stay current for the whole run, backdated for clock skew between issue and admission.
const GRANT_LIFETIME_MS: u64 = 3_600_000;
const GRANT_BACKDATE_MS: u64 = 60_000;
/// Heartbeats every 500 ms and elections after 2–4 s at the recipe's 5/20–40 ticks, with the
/// recipe-derived 1 s peer exchange timeout. The recipe unit fixtures' 10 ms tick (elections after
/// 200–400 ms) churns elections on a loaded CI host even with every voter up.
pub(in super::super) const DEFAULT_TICK_MS: u64 = 100;
const ALLOWED_OPERATIONS: [&str; 10] = [
    "init",
    "serve",
    "probe",
    "read",
    "write",
    "teardown",
    "stop",
    "setup",
    "recover",
    "final-read",
];

/// Per-node operator choices the harness varies; everything else is the recipe's.
#[derive(Debug, Clone, Copy)]
pub(in super::super) struct Tuning {
    /// Raft tick of this node's timers: its election and heartbeat periods scale with it.
    pub tick_ms: u64,
    /// Durable log record capacity, when it differs from the recipe's.
    pub max_log_records: Option<u64>,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            tick_ms: DEFAULT_TICK_MS,
            max_log_records: None,
        }
    }
}

/// One node's unsigned grant (carrying its configuration) and its node-owned secrets.
pub(in super::super) struct NodeMaterial {
    pub node_id: String,
    pub endpoint: std::net::SocketAddr,
    pub grant: crate::live_reliability::authority::Grant,
    pub transport_secret: [u8; 32],
    pub probe_secret: [u8; 32],
}

/// Everything the operator signs and provisions, before any node root exists.
pub(in super::super) struct Material {
    pub operator_secret: [u8; 32],
    pub policy: crate::live_reliability::authority::Policy,
    pub workload: crate::live_reliability::profile::Register,
    pub nodes: Vec<NodeMaterial>,
    /// The claims on every node's ports; whoever runs the hosts holds them until the hosts stop.
    pub ports: crate::test_loopback::PortClaims,
}

pub(in super::super) fn materialize(tunings: [Tuning; 3]) -> crate::failures::Result<Material> {
    let source = crate::daemon_core::fixture_source_gate_for_tests()?;
    let (sockets, ports) = super::super::support::ports::reserve_sockets()?;
    let nodes = NODES
        .iter()
        .zip(&sockets)
        .zip(0u8..)
        .map(|((node_id, sockets), index)| {
            node_input(
                MemberSeed {
                    node_id,
                    index,
                    source_binding_ref: source.binding_ref(),
                },
                sockets,
            )
        })
        .collect::<Vec<_>>();
    let workload = super::super::support::register::workload(&sockets);
    let mut output = super::super::super::recipe::materialize(recipe_input(nodes, workload.clone())?)?;
    let nodes: Vec<NodeMaterial> = NODES
        .iter()
        .zip(tunings)
        .zip(0u8..)
        .map(|((node_id, tuning), index)| node_material(&mut output, node_id, index, tuning))
        .collect::<crate::failures::Result<_>>()?;
    debug_assert_eq!(nodes.len(), NODES.len());
    debug_assert_eq!(workload.endpoints.len(), NODES.len());
    Ok(Material {
        operator_secret: OPERATOR_SECRET,
        policy: output.unsigned_policy,
        workload,
        nodes,
        ports,
    })
}

fn node_material(
    output: &mut super::super::super::recipe::Output,
    node_id: &str,
    index: u8,
    tuning: Tuning,
) -> crate::failures::Result<NodeMaterial> {
    let mut configuration = output.configurations.remove(node_id).ok_or_else(|| invalid("missing configuration"))?;
    super::super::super::recipe::node::retick(&mut configuration, tuning.tick_ms);
    if let Some(records) = tuning.max_log_records {
        super::super::super::recipe::node::rebind_durable_log_records(&mut configuration, records)?;
    }
    let mut grant = output.unsigned_grants.remove(node_id).ok_or_else(|| invalid("missing grant"))?;
    grant.configuration = serde_json::to_value(&configuration).map_err(|error| invalid(error.to_string()))?;
    Ok(NodeMaterial {
        node_id: node_id.into(),
        endpoint: configuration.admission.endpoint,
        grant,
        transport_secret: transport_secret(configuration.admission.endpoint),
        probe_secret: [PROBE_SECRET_BASE + index; 32],
    })
}

fn recipe_input(
    nodes: Vec<super::super::super::recipe::NodeInput>,
    workload: crate::live_reliability::profile::Register,
) -> crate::failures::Result<super::super::super::recipe::Input> {
    let now = now_ms()?;
    debug_assert_eq!(nodes.len(), NODES.len());
    debug_assert!(now >= GRANT_BACKDATE_MS);
    Ok(super::super::super::recipe::Input {
        run_id: RUN_ID.into(),
        group: super::super::support::register::group(),
        workload,
        registry: super::super::super::setup::registry::CatalogAdmission {
            object_key: OBJECT_KEY.into(),
            command_schema_ref: reference("command-schema"),
            endpoints: VALUES.map(|value| (value, reference(&format!("registry-value-{value}")))).into(),
        },
        operator: super::super::super::recipe::OperatorInput {
            public_key: public(OPERATOR_SECRET),
            policy_generation: 1,
            allowed_operations: ALLOWED_OPERATIONS.map(String::from).into(),
            not_before_ms: now - GRANT_BACKDATE_MS,
            expires_at_ms: now + GRANT_LIFETIME_MS,
            max_grant_lifetime_ms: GRANT_LIFETIME_MS + GRANT_BACKDATE_MS,
        },
        mechanisms: super::super::super::recipe::MechanismInput {
            protocol_id: "registry-protocol".into(),
            adapter_id: "redb".into(),
            namespace_id: "registry".into(),
            registration_authority_ref: reference("registration-capability"),
            operation_deadline_ticks: 500,
            max_span_ticks: 100_000,
        },
        nodes,
        handler_ref: reference("handler"),
        tick_ms: DEFAULT_TICK_MS,
    })
}

#[derive(Clone, Copy)]
struct MemberSeed<'a> {
    node_id: &'a str,
    index: u8,
    source_binding_ref: &'a str,
}

fn node_input(
    seed: MemberSeed<'_>,
    sockets: &super::super::support::ports::Sockets,
) -> super::super::super::recipe::NodeInput {
    super::super::super::recipe::NodeInput {
        node_id: seed.node_id.into(),
        grant_id: format!("grant-{}", seed.node_id),
        source_binding_ref: seed.source_binding_ref.into(),
        endpoint: sockets.endpoint,
        transport_public_key: public(transport_secret(sockets.endpoint)),
        transport_key_file: TRANSPORT_KEY_FILE.into(),
        bind_addr: sockets.bind,
        client_bind_addr: sockets.client,
        unicast_bind_ref: None,
        probe_public_key: public([PROBE_SECRET_BASE + seed.index; 32]),
        client_public_key: public(CLIENT_SECRET),
        client_scope_ref: reference("client-scope"),
        transport_capability_ref: reference("transport-capability"),
        time_capability_ref: reference("time-capability"),
        listener_identity_ref: reference(&format!("listener-{}", seed.node_id)),
        peer_context_ref: reference("peer-context"),
        locator_cohort_ref: reference("locator-cohort"),
        validity: super::super::super::profiles::EndpointValidityCohortDto {
            cohort_ref: reference("validity"),
            not_before_tick: 0,
            expires_at_tick: 100_000,
        },
        observed_tick: 1,
        transport_admission: super::super::super::profiles::EndpointAdmissionStateDto {
            registration_active: true,
            transport_capability_active: true,
            protocol_capability_active: true,
            profile_active: true,
            listener_ready: true,
        },
        transport_session_ref: reference(&format!("session-{}", seed.node_id)),
        storage_namespace: "coordination".into(),
        health_path: HEALTH_PATH.into(),
        supervision_ref: reference("supervision"),
        bindings: crate::fabric_consistency::raft::REQUIRED_REPLICA_PORTS
            .iter()
            .map(|(port, version)| super::super::super::setup::launch::PortBinding {
                port_id: (*port).into(),
                version: (*version).into(),
                implementation_profile: "experimental".into(),
                binding_ref: reference(&format!("binding:{}:{port}", seed.node_id)),
            })
            .collect(),
    }
}

pub(in super::super) fn reference(label: &str) -> String {
    crate::codec::canonical_hash(&crate::codec::record("reliability-harness-reference", vec![crate::codec::string(
        label,
    )]))
    .expect("canonical harness reference")
}

/// The transport secret of the node whose public endpoint is `endpoint`. Live clusters claim
/// disjoint ports, so no two live nodes of different clusters share a transport identity.
fn transport_secret(endpoint: std::net::SocketAddr) -> [u8; 32] {
    blake3::derive_key(TRANSPORT_KEY_CONTEXT, endpoint.to_string().as_bytes())
}

fn public(secret: [u8; 32]) -> String {
    iroh::SecretKey::from_bytes(&secret).public().to_string()
}

fn now_ms() -> crate::failures::Result<u64> {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| invalid(error.to_string()))?;
    u64::try_from(elapsed.as_millis()).map_err(|error| invalid(error.to_string()))
}

pub(in super::super) fn invalid(message: impl Into<String>) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}

/// Two live cohorts never share an address or a transport identity, so neither can reach or
/// authenticate as a node of the other. Before claims, a port one cohort released could be handed
/// to another while the first still dialled it, and the second answered with the same node keys.
#[test]
fn two_running_clusters_claim_disjoint_endpoints_and_distinct_transport_identities() {
    let first = materialize(Default::default()).expect("first cohort");
    let second = materialize(Default::default()).expect("second cohort");
    let endpoints = |material: &Material| material.nodes.iter().map(|node| node.endpoint).collect::<Vec<_>>();
    let secrets = |material: &Material| material.nodes.iter().map(|node| node.transport_secret).collect::<Vec<_>>();
    assert!(endpoints(&first).iter().all(|endpoint| !endpoints(&second).contains(endpoint)));
    assert!(secrets(&first).iter().all(|secret| !secrets(&second).contains(secret)));
    let keys = secrets(&first).into_iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(keys.len(), NODES.len(), "one transport identity per node");
    assert_eq!(transport_secret(first.nodes[0].endpoint), first.nodes[0].transport_secret, "derived, not drawn");
}
