//! The three-node recipe cohort: OS-assigned loopback ports, a test operator, a shared client key,
//! and the node daemon's explicit fixture source binding. The recipe materializes every node's
//! configuration and unsigned grant; the harness only varies documented per-node operator choices.

pub(super) const NODES: [&str; 3] = ["node-a", "node-b", "node-c"];
pub(super) const RUN_ID: &str = "reliability-harness";
pub(super) const CLIENT_PROCESS: &str = "client";
pub(super) const OBJECT_KEY: &str = "registry";
pub(super) const CLIENT_SECRET: [u8; 32] = [42; 32];
pub(super) const TRANSPORT_KEY_FILE: &str = "transport-key.json";
/// Register values the workload admits; every write names one of them.
pub(super) const VALUES: [i64; 2] = [1, 2];
/// The node daemon status shell's current health receipt.
const HEALTH_PATH: &str = "health-receipt.preserves";
const OPERATOR_SECRET: [u8; 32] = [41; 32];
const TRANSPORT_SECRET_BASE: u8 = 50;
const PROBE_SECRET_BASE: u8 = 60;
/// Grants stay current for the whole run, backdated for clock skew between issue and admission.
const GRANT_LIFETIME_MS: u64 = 3_600_000;
const GRANT_BACKDATE_MS: u64 = 60_000;
/// Heartbeats every 500 ms and elections after 2–4 s at the recipe's 5/20–40 ticks, with the
/// recipe-derived 1 s peer exchange timeout. The recipe unit fixtures' 10 ms tick (elections after
/// 200–400 ms) churns elections on a loaded CI host even with every voter up.
pub(super) const DEFAULT_TICK_MS: u64 = 100;
const RESERVATION_ATTEMPTS: usize = 64;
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
pub(super) struct Tuning {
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
pub(super) struct NodeMaterial {
    pub node_id: String,
    pub endpoint: std::net::SocketAddr,
    pub grant: crate::live_reliability::authority::Grant,
    pub transport_secret: [u8; 32],
    pub probe_secret: [u8; 32],
}

/// Everything the operator signs and provisions, before any node root exists.
pub(super) struct Material {
    pub operator_secret: [u8; 32],
    pub policy: crate::live_reliability::authority::Policy,
    pub workload: crate::live_reliability::profile::Register,
    pub nodes: Vec<NodeMaterial>,
}

struct Sockets {
    endpoint: std::net::SocketAddr,
    bind: std::net::SocketAddr,
    client: std::net::SocketAddr,
}

pub(super) fn materialize(tunings: [Tuning; 3]) -> crate::error::Result<Material> {
    let source = crate::node_daemon::fixture_source_gate_for_tests()?;
    let sockets = reserve_sockets()?;
    let nodes = NODES
        .iter()
        .zip(&sockets)
        .zip(0u8..)
        .map(|((node_id, sockets), index)| node_input(node_id, index, sockets, source.binding_ref()))
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| invalid("the recipe takes exactly three nodes"))?;
    let workload = workload(&sockets);
    let mut output = super::super::recipe::materialize(recipe_input(nodes, workload.clone())?)?;
    let nodes = NODES
        .iter()
        .zip(tunings)
        .zip(0u8..)
        .map(|((node_id, tuning), index)| node_material(&mut output, node_id, index, tuning))
        .collect::<crate::error::Result<_>>()?;
    Ok(Material {
        operator_secret: OPERATOR_SECRET,
        policy: output.unsigned_policy,
        workload,
        nodes,
    })
}

fn node_material(
    output: &mut super::super::recipe::Output,
    node_id: &str,
    index: u8,
    tuning: Tuning,
) -> crate::error::Result<NodeMaterial> {
    let mut configuration = output.configurations.remove(node_id).ok_or_else(|| invalid("missing configuration"))?;
    configuration.time.tick_ms = tuning.tick_ms;
    if let Some(records) = tuning.max_log_records {
        super::super::recipe::rebind_durable_log_records(&mut configuration, records)?;
    }
    let mut grant = output.unsigned_grants.remove(node_id).ok_or_else(|| invalid("missing grant"))?;
    grant.configuration = serde_json::to_value(&configuration).map_err(|error| invalid(error.to_string()))?;
    Ok(NodeMaterial {
        node_id: node_id.into(),
        endpoint: configuration.admission.endpoint,
        grant,
        transport_secret: [TRANSPORT_SECRET_BASE + index; 32],
        probe_secret: [PROBE_SECRET_BASE + index; 32],
    })
}

fn recipe_input(
    nodes: [super::super::recipe::NodeInput; 3],
    workload: crate::live_reliability::profile::Register,
) -> crate::error::Result<super::super::recipe::Input> {
    let now = now_ms()?;
    Ok(super::super::recipe::Input {
        run_id: RUN_ID.into(),
        group: group(),
        workload,
        registry: super::super::registry::RegistryAdmission {
            object_key: OBJECT_KEY.into(),
            command_schema_ref: reference("command-schema"),
            endpoints: VALUES.map(|value| (value, reference(&format!("registry-value-{value}")))).into(),
        },
        operator: super::super::recipe::OperatorInput {
            public_key: public(OPERATOR_SECRET),
            policy_generation: 1,
            allowed_operations: ALLOWED_OPERATIONS.map(String::from).into(),
            not_before_ms: now - GRANT_BACKDATE_MS,
            expires_at_ms: now + GRANT_LIFETIME_MS,
            max_grant_lifetime_ms: GRANT_LIFETIME_MS + GRANT_BACKDATE_MS,
        },
        mechanisms: super::super::recipe::MechanismInput {
            protocol_id: "registry-protocol".into(),
            adapter_id: "redb".into(),
            namespace_id: "registry".into(),
            registration_authority_ref: reference("registration-capability"),
            operation_deadline_ticks: 500,
            max_duration_ticks: 100_000,
        },
        nodes,
        handler_ref: reference("handler"),
        tick_ms: DEFAULT_TICK_MS,
    })
}

fn node_input(
    node_id: &str,
    index: u8,
    sockets: &Sockets,
    source_binding_ref: &str,
) -> super::super::recipe::NodeInput {
    super::super::recipe::NodeInput {
        node_id: node_id.into(),
        grant_id: format!("grant-{node_id}"),
        source_binding_ref: source_binding_ref.into(),
        endpoint: sockets.endpoint,
        transport_public_key: public([TRANSPORT_SECRET_BASE + index; 32]),
        transport_key_file: TRANSPORT_KEY_FILE.into(),
        bind_addr: sockets.bind,
        client_bind_addr: sockets.client,
        probe_public_key: public([PROBE_SECRET_BASE + index; 32]),
        client_public_key: public(CLIENT_SECRET),
        client_scope_ref: reference("client-scope"),
        transport_capability_ref: reference("transport-capability"),
        time_capability_ref: reference("time-capability"),
        listener_identity_ref: reference(&format!("listener-{node_id}")),
        peer_context_ref: reference("peer-context"),
        locator_cohort_ref: reference("locator-cohort"),
        validity: super::super::profiles::EndpointValidityCohortDto {
            cohort_ref: reference("validity"),
            not_before_tick: 0,
            expires_at_tick: 100_000,
        },
        observed_tick: 1,
        transport_admission: super::super::profiles::EndpointAdmissionStateDto {
            registration_active: true,
            transport_capability_active: true,
            protocol_capability_active: true,
            profile_active: true,
            listener_ready: true,
        },
        transport_session_ref: reference(&format!("session-{node_id}")),
        storage_namespace: "coordination".into(),
        health_path: HEALTH_PATH.into(),
        supervision_ref: reference("supervision"),
        bindings: crate::fabric_consistency::raft::REQUIRED_REPLICA_PORTS
            .iter()
            .map(|(port, version)| super::super::launch::PortBinding {
                port_id: (*port).into(),
                version: (*version).into(),
                implementation_profile: "experimental".into(),
                binding_ref: reference(&format!("binding:{node_id}:{port}")),
            })
            .collect(),
    }
}

fn group() -> super::super::consensus::Group {
    super::super::consensus::Group {
        group_id: "registry-group".into(),
        extension_id: "registry-extension".into(),
        service_id: "registry-service".into(),
        service_generation: 1,
        application_manifest_ref: reference("application-manifest"),
        engine_algorithm_profile: crate::fabric_consistency::raft::LIVE_RAFT_ALGORITHM_PROFILE.into(),
        engine_implementation_profile: crate::fabric_consistency::raft::LIVE_RAFT_IMPLEMENTATION_PROFILE.into(),
        membership_ref: reference("membership"),
        config_epoch: 1,
        placement_ref: reference("placement"),
        fencing_ref: reference("fencing"),
        fencing_epoch: 1,
        resource_profile_ref: reference("resources"),
        policy_refs: vec![reference("consistency-policy")],
        non_claims: vec!["live-startup-does-not-prove-production-consensus".into()],
        max_command_bytes: 65_536,
        max_in_flight_operations: 32,
    }
}

fn workload(sockets: &[Sockets]) -> crate::live_reliability::profile::Register {
    crate::live_reliability::profile::Register {
        schema: "molten.live-register-profile.v1".into(),
        group: "registry-group".into(),
        service: "registry-service".into(),
        keys: vec![OBJECT_KEY.into()],
        initial_value: None,
        values: VALUES.to_vec(),
        generator_ref: reference("generator"),
        adapter_ref: reference("adapter"),
        model_ref: reference("model"),
        outcome_ref: reference("outcome"),
        seed: 1,
        read_weight: 1,
        write_weight: 1,
        clients: vec![CLIENT_PROCESS.into()],
        endpoints: sockets.iter().map(|sockets| sockets.endpoint.to_string()).collect(),
        concurrency: 1,
        operations: 16,
        control_operations: 4,
        consistency_model: "register".into(),
        recovery: crate::live_reliability::profile::RecoveryBounds {
            timeout_ms: 10_000,
            stable_membership_observations: 2,
            require_all_endpoint_reads: true,
        },
        evidence: crate::live_reliability::profile::EvidenceBounds {
            max_attempts_per_operation: 1,
            max_events: 64,
            max_uncertain: 16,
            max_bytes: 1_048_576,
            checker_states: 1000,
            checker_branches: 1000,
            checker_memo_bytes: 1_048_576,
            checker_reductions: 1000,
        },
    }
}

/// Reserve every node's public TCP endpoint and Iroh listener/client UDP sockets from the OS. All
/// reservations are held until the nine ports are chosen, so they are distinct across both
/// protocols, then released for the hosts to bind.
fn reserve_sockets() -> crate::error::Result<Vec<Sockets>> {
    let mut reservation = Reservation::default();
    NODES
        .iter()
        .map(|_| {
            Ok(Sockets {
                endpoint: reservation.reserve(Protocol::Tcp)?,
                bind: reservation.reserve(Protocol::Udp)?,
                client: reservation.reserve(Protocol::Udp)?,
            })
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Protocol {
    Tcp,
    Udp,
}

#[derive(Default)]
struct Reservation {
    ports: std::collections::BTreeSet<u16>,
    tcp: Vec<std::net::TcpListener>,
    udp: Vec<std::net::UdpSocket>,
}

impl Reservation {
    fn reserve(&mut self, protocol: Protocol) -> crate::error::Result<std::net::SocketAddr> {
        let loopback = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0));
        for _ in 0..RESERVATION_ATTEMPTS {
            let address = match protocol {
                Protocol::Tcp => self.hold_tcp(loopback)?,
                Protocol::Udp => self.hold_udp(loopback)?,
            };
            if self.ports.insert(address.port()) {
                return Ok(address);
            }
        }
        Err(invalid("no distinct loopback port within the reservation bound"))
    }

    fn hold_tcp(&mut self, loopback: std::net::SocketAddr) -> crate::error::Result<std::net::SocketAddr> {
        let socket = std::net::TcpListener::bind(loopback).map_err(crate::error::Failure::from)?;
        let address = socket.local_addr().map_err(crate::error::Failure::from)?;
        self.tcp.push(socket);
        Ok(address)
    }

    fn hold_udp(&mut self, loopback: std::net::SocketAddr) -> crate::error::Result<std::net::SocketAddr> {
        let socket = std::net::UdpSocket::bind(loopback).map_err(crate::error::Failure::from)?;
        let address = socket.local_addr().map_err(crate::error::Failure::from)?;
        self.udp.push(socket);
        Ok(address)
    }
}

pub(super) fn reference(label: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("reliability-harness-reference", vec![
        crate::preserves_rail::string(label),
    ]))
    .expect("canonical harness reference")
}

fn public(secret: [u8; 32]) -> String {
    iroh::SecretKey::from_bytes(&secret).public().to_string()
}

fn now_ms() -> crate::error::Result<u64> {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| invalid(error.to_string()))?;
    u64::try_from(elapsed.as_millis()).map_err(|error| invalid(error.to_string()))
}

pub(super) fn invalid(message: impl Into<String>) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(message)
}
