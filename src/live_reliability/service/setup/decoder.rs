#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    pub schema: String,
    pub node_id: String,
    pub group: super::super::setup::consensus::Group,
    pub membership: super::super::setup::consensus::Membership,
    pub replica: super::super::setup::consensus::Replica,
    pub bindings: Vec<super::super::setup::launch::PortBinding>,
    pub durability: Durability,
    pub transport: super::super::setup::network::Transport,
    pub time: Time,
    pub registry: super::super::setup::registry::CatalogAdmission,
    pub admission: super::super::runner::runtime::HostAdmission,
    pub handler_ref: String,
    #[serde(rename = "ingress_capacity")]
    pub ingress_event_cap: usize,
    /// Deliveries admitted per `ingress_delivery_window_ms`; a rate, not a lifetime total.
    #[serde(rename = "ingress_delivery_limit")]
    pub ingress_delivery_cap: u64,
    pub ingress_delivery_window_ms: u64,
    pub health_path: String,
    pub peer_probes: std::collections::BTreeMap<String, super::super::runner::leader::PeerProbe>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Durability {
    pub profile: super::super::profiles::DurableStateProfileDto,
    pub namespace: super::super::profiles::DurableNamespaceDescriptorDto,
    pub storage_namespace: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Time {
    pub profile: super::super::profiles::TimeProfileDescriptorDto,
    pub capability_ref: String,
    pub tick_ms: u64,
}

impl Configuration {
    pub fn load(
        authority: &super::super::operator::access::Authorization,
        source: &crate::kernel::ValidatedNodeSourceGate,
    ) -> crate::failures::Result<(Self, crate::fabric_consistency::Group)> {
        authority.grant.verify_current(&authority.root)?;
        let configuration: Self = serde_json::from_value(authority.grant.configuration().clone())
            .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?;
        let is_schema_bad =
            configuration.schema != "molten.live-registry-service.v1" || configuration.bindings.len() != 7;
        let is_ingress_bad = !(1..=256).contains(&configuration.ingress_event_cap)
            || !(1..=65_536).contains(&configuration.ingress_delivery_cap);
        let is_timing_bad = !(1..=60_000).contains(&configuration.ingress_delivery_window_ms)
            || !(1..=30_000).contains(&configuration.time.tick_ms);
        if is_schema_bad || is_ingress_bad || is_timing_bad {
            return Err(crate::failures::Failure::invalid_harness(
                "invalid bounded coordination service configuration",
            ));
        }
        configuration.admission.validate()?;
        admit_failover(&configuration)?;
        super::super::setup::snapshot::admit_configuration(&configuration)?;
        crate::node_state::RelativePath::parse(&configuration.health_path)?;
        let group = configuration.group.open(authority.grant.grant_ref())?;
        let grant = authority.grant.grant();
        let is_grant_identity_bad = grant.node_id != configuration.node_id
            || grant.group_ref != group.binding_ref
            || grant.membership_ref != configuration.membership.membership_ref;
        let is_grant_binding_bad = grant.source_binding_ref != source.binding_ref()
            || grant.generation != group.service_generation
            || grant.endpoint != configuration.admission.endpoint.to_string();
        let is_replica_protocol_bad = configuration.replica.group_binding_ref != group.binding_ref
            || configuration.replica.protocol_ref.is_empty()
            || configuration.transport.protocol.service_id != group.service_id;
        let is_transport_peers_bad = configuration.transport.protocol.extension_id != group.extension_id
            || configuration.transport.protocol.generation != group.service_generation
            || configuration.durability.namespace.generation != group.service_generation
            || configuration.transport.peers.keys().any(|peer| !configuration.membership.voters.contains(peer));
        if is_grant_identity_bad || is_grant_binding_bad {
            return Err(crate::failures::Failure::invalid_harness("service configuration differs from signed grant"));
        }
        if is_replica_protocol_bad || is_transport_peers_bad {
            return Err(crate::failures::Failure::invalid_harness("service configuration differs from signed grant"));
        }
        debug_assert_eq!(configuration.node_id, grant.node_id);
        debug_assert_eq!(configuration.replica.group_binding_ref, group.binding_ref);
        Ok((configuration, group))
    }

    fn open_durability(
        durability: &Durability,
        replica: &super::super::setup::consensus::Replica,
        authority: &super::super::operator::access::Authorization,
    ) -> crate::failures::Result<(crate::fabric_consistency::raft::RedbReplicaPort, bool)> {
        let profile = durability.profile.clone().into_profile()?;
        let namespace = durability.namespace.clone().into_descriptor(&profile)?;
        let retention_authority_ref = namespace.retention_authority_ref.clone();
        let root = crate::local_store::DurableStoreRoot::from_ledger(
            &authority.root.ledger_store()?,
            &crate::local_store::Locator::parse(&durability.storage_namespace)?,
        )?;
        let adapter = crate::fabric_durability::RedbDurableStateAdapter::open_root(root, profile, namespace)?;
        let is_recovery = !adapter.state().durable_log.is_empty() || !adapter.state().snapshots.is_empty();
        let port = crate::fabric_consistency::raft::RedbReplicaPort::new(
            adapter,
            crate::fabric_consistency::raft::ReplicaStorageRefs {
                durable_log_ref: replica.durable_log_ref.clone(),
                snapshot_store_ref: replica.snapshot_store_ref.clone(),
            },
        )?;
        // r[impl molten.consensus.durable_log_compaction]
        let port = match retention_authority_ref {
            Some(authority_ref) => port.with_retention_authority(authority_ref)?,
            None => port,
        };
        debug_assert!(!replica.durable_log_ref.is_empty());
        debug_assert!(!replica.snapshot_store_ref.is_empty());
        Ok((port, is_recovery))
    }

    pub async fn assemble(
        self,
        authority: super::super::operator::access::Authorization,
        source_gate: crate::kernel::ValidatedNodeSourceGate,
        group: crate::fabric_consistency::Group,
    ) -> crate::failures::Result<super::super::runner::runtime::Host> {
        authority.require("serve")?;
        super::super::setup::snapshot::admit_configuration(&self)?;
        let production = self.pin_production(&authority.root, &source_gate)?;
        let (durability, is_recovery) = Self::open_durability(&self.durability, &self.replica, &authority)?;
        let transport = self.transport.open(&authority, &self.replica.protocol_ref).await?;
        let timer = self.time.profile.into_descriptor()?;
        debug_assert_eq!(self.node_id, authority.grant.node_id());
        debug_assert_eq!(self.replica.group_binding_ref, group.binding_ref);
        super::super::setup::launch::start(super::super::setup::launch::Startup {
            group,
            node_id: self.node_id,
            membership: self.membership.decode(),
            profile: self.replica.decode(),
            bindings: self.bindings,
            durability,
            transport: transport.port,
            listener: transport.listener,
            ingress: crate::fabric_consistency::raft::ReplicaIngressConfig {
                session_ref: authority.grant.grant().transport_session_ref.clone(),
                accept_timeout: std::time::Duration::from_millis(self.transport.timeout_ms),
                event_cap: self.ingress_event_cap,
                delivery_cap: self.ingress_delivery_cap,
                delivery_window: std::time::Duration::from_millis(self.ingress_delivery_window_ms),
            },
            timer: crate::fabric_consistency::raft::TokioReplicaConfig {
                profile: timer.profile,
                generation: self.replica.service_generation,
                service_id: self.admission.profile.service.clone(),
                capability_ref: self.time.capability_ref,
                entropy_binding_ref: self.replica.entropy_profile_ref.clone(),
                tick_duration: std::time::Duration::from_millis(self.time.tick_ms),
                heartbeat_ticks: self.replica.heartbeat_ticks,
                election_min_ticks: self.replica.election_min_ticks,
                election_max_ticks: self.replica.election_max_ticks,
            },
            registry: super::super::setup::registry::Catalog::new(self.registry)?,
            handler_ref: self.handler_ref,
            host: self.admission,
            is_recovery,
            source_gate,
            authorization: authority,
            health_path: self.health_path,
            peer_probes: self.peer_probes,
            transport_registration: transport.registration,
            production,
        })
        .await
    }

    /// Decide production admission once for this start, on the startup source binding this node
    /// admitted, when the state root selects a declared environment; the cohort must be exactly the
    /// declared hosts. A policy that names another startup source binding (an upgraded binary's
    /// node, say) leaves this start in the bound denial and records why. A selection that does not
    /// verify or scope, or a policy for this binding that still denies, fails the start.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    // r[impl molten.fabric_consistency.production_admission_source_binding]
    fn pin_production(
        &self,
        root: &crate::node_state::DirectoryRoot,
        source_gate: &crate::kernel::ValidatedNodeSourceGate,
    ) -> crate::failures::Result<Option<crate::fabric_consistency::raft::source::PinnedProductionAdmission>> {
        crate::fabric_consistency::raft::source::PinnedProductionAdmission::pin_at_start(
            root,
            &crate::fabric_consistency::raft::source::CohortMembership {
                node_id: &self.node_id,
                voters: &self.membership.voters,
                public_endpoints: &self.admission.peers,
                peer_bind: self.transport.bind_addr,
                client_bind: self.transport.client_bind_addr,
            },
            source_gate.binding_ref(),
        )
    }
}

/// Diagnostic code of a configuration whose peer exchange timeout is not below its minimum
/// election timeout.
pub(in super::super) const TRANSPORT_TIMEOUT_NOT_BELOW_ELECTION: &str = "transport-timeout-not-below-election-timeout";

/// Diagnostic code of a configuration in which a follower skipped for its redial interval could
/// miss its leader for its whole minimum election timeout.
pub(in super::super) const REDIAL_NOT_BELOW_ELECTION: &str = "redial-not-below-election-timeout";

/// A Raft step that sends to a stopped voter waits up to one exchange timeout, so a timeout at or
/// above the minimum election timeout lets the survivors time out before they hear the leader:
/// such a cohort cannot fail over. A voter whose dials failed is skipped for the redial interval,
/// and then needs one dial and one heartbeat period to hear the leader again, so that sum must stay
/// below the minimum election timeout too, or a briefly unreachable follower deposes its leader.
// r[impl molten.fabric_transport.raft_peer_auth_and_isolation]
// r[impl molten.consensus.raft_unreachable_peer_send_bound]
pub(in super::super) fn admit_failover(configuration: &Configuration) -> crate::failures::Result<()> {
    let election_ms = configuration.replica.election_min_ticks.saturating_mul(configuration.time.tick_ms);
    if configuration.transport.timeout_ms >= election_ms {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{TRANSPORT_TIMEOUT_NOT_BELOW_ELECTION}: transport timeout {} ms, minimum election timeout {election_ms} ms",
            configuration.transport.timeout_ms
        )));
    }
    let bounds = crate::fabric_consistency::raft::ReplicaSendBounds::from_transport_timeout(
        std::time::Duration::from_millis(configuration.transport.timeout_ms),
    )?;
    let heartbeat_ms = configuration.replica.heartbeat_ticks.saturating_mul(configuration.time.tick_ms);
    let silence = bounds
        .redial_after
        .saturating_add(bounds.dial)
        .saturating_add(std::time::Duration::from_millis(heartbeat_ms));
    if silence >= std::time::Duration::from_millis(election_ms) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{REDIAL_NOT_BELOW_ELECTION}: redial, dial and heartbeat take {silence:?}, minimum election timeout \
             {election_ms} ms"
        )));
    }
    debug_assert!(configuration.transport.timeout_ms < election_ms);
    debug_assert!(silence < std::time::Duration::from_millis(election_ms));
    Ok(())
}
