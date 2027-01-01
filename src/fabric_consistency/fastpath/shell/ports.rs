//! The fast-path service's ports: the durable acceptance table over Redb, the routing profile,
//! and the fast-path transport over its own Iroh ALPN.

type Record = molten_fastpath_core::acceleration::accept::AcceptanceRecord;
type Persisted = molten_fastpath_core::acceleration::accept::PersistedAcceptance;
type Command = molten_fastpath_core::acceleration::charter::BoundCommand;

pub type FastPathSendFuture<'a> = std::pin::Pin<Box<dyn Future<Output = crate::failures::Result<()>> + 'a>>;

/// The fast-path wire as the service sees it.
pub trait FastPathTransport {
    fn send_frame<'a>(&'a mut self, frame: &'a super::FastPathFrame) -> FastPathSendFuture<'a>;

    /// The next delivered frame, if one is already queued. An error is a failed transport: the
    /// supervisor stops the shell and the service falls back to the original path.
    fn receive_frame(&mut self) -> crate::failures::Result<Option<super::FastPathFrame>>;
}

/// Everything an admitted fast path binds; a service that is not admitted touches none of it.
pub struct FastPathPorts<T, R, B> {
    pub descriptor: molten_fastpath_core::acceleration::blueprint::AccelerationDescriptor,
    pub service_profile_ref: String,
    /// The replica's storage namespace, where the fast-acceptance table is created on start.
    pub storage: molten_node_host::node_state::Scope,
    pub transport: T,
    pub router: R,
    pub buffer: B,
    /// The time port: the monotonic clock every telemetry tick, window, and deadline reads.
    pub clock: fn() -> std::time::Instant,
    /// How often health and resource telemetry is sampled for the router; at least one tick.
    pub sample_interval: std::time::Duration,
}

/// The durable acceptance table over the replica's Redb storage.
#[derive(Debug)]
pub struct RedbAcceptance {
    table: crate::fabric_consistency::raft::FastAcceptanceTable,
}

impl RedbAcceptance {
    pub fn open(storage: &molten_node_host::node_state::Scope) -> crate::failures::Result<Self> {
        Ok(Self {
            table: crate::fabric_consistency::raft::FastAcceptanceTable::open(storage)?,
        })
    }

    /// The installed view and its durable records, each with the command it accepted.
    pub fn restore(&self) -> crate::failures::Result<(u64, Vec<(Persisted, Command)>)> {
        let loaded = self.table.load()?;
        let records = loaded
            .records
            .into_iter()
            .map(|(_, durability_ref, bytes)| {
                let record = super::record_of(&bytes)?;
                let command = record.command.clone();
                Ok((Persisted { record, durability_ref }, command))
            })
            .collect::<crate::failures::Result<_>>()?;
        Ok((loaded.view, records))
    }
}

impl super::AcceptanceDurability for RedbAcceptance {
    fn persist(&mut self, record: &Record) -> crate::failures::Result<String> {
        let bytes = super::record_bytes(record)?;
        self.table.append(record.acceleration_view, &bytes)
    }

    fn install(&mut self, view: u64) -> crate::failures::Result<()> {
        self.table.install(view)
    }
}

/// Routing from the typed routing profile over the shell's bounded telemetry window, which the
/// service feeds measured telemetry at ticks of its time port.
pub struct HelmRouter {
    profile: molten_fastpath_core::acceleration::helm::course::RoutingProfile,
    window: molten_fastpath_core::acceleration::helm::gauge::TelemetryWindow,
    regressed: u64,
}

impl HelmRouter {
    pub fn new(
        profile: molten_fastpath_core::acceleration::helm::course::RoutingProfile,
        window: molten_fastpath_core::acceleration::helm::gauge::TelemetryWindow,
    ) -> Self {
        Self {
            profile,
            window,
            regressed: 0,
        }
    }

    pub fn window(&self) -> &molten_fastpath_core::acceleration::helm::gauge::TelemetryWindow {
        &self.window
    }

    pub fn window_mut(&mut self) -> &mut molten_fastpath_core::acceleration::helm::gauge::TelemetryWindow {
        &mut self.window
    }

    /// Observations refused because their tick ran behind the window's.
    pub fn regressed(&self) -> u64 {
        self.regressed
    }
}

impl super::FastPathRouter for HelmRouter {
    fn route(
        &mut self,
        availability: molten_fastpath_core::acceleration::compose::PathAvailability,
    ) -> molten_fastpath_core::acceleration::helm::RouteDecision {
        molten_fastpath_core::acceleration::helm::route(&self.profile, &self.window, availability)
    }

    // r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
    fn observe(&mut self, tick: u64, observations: &[molten_fastpath_core::acceleration::helm::gauge::Observation]) {
        let mut refused = u64::from(self.window.advance(tick).is_err());
        for observation in observations {
            refused = refused.saturating_add(u64::from(self.window.observe(tick, *observation).is_err()));
        }
        self.regressed = self.regressed.saturating_add(refused);
    }
}

/// The fast-path wire over Iroh: outbound exchanges on the fast-path ALPN, inbound frames from the
/// fast-path listener through the authenticated, budgeted ingress pump.
pub struct IrohFastPath {
    outbound: crate::fabric_consistency::raft::FastPathTransportPort,
    inbound: crate::fabric_consistency::raft::ReplicaIngressPump<crate::fabric_consistency::raft::FastPathFrameSource>,
    undecodable: u64,
}

impl IrohFastPath {
    pub fn new(
        outbound: crate::fabric_consistency::raft::FastPathTransportPort,
        inbound: crate::fabric_consistency::raft::ReplicaIngressPump<
            crate::fabric_consistency::raft::FastPathFrameSource,
        >,
    ) -> Self {
        Self {
            outbound,
            inbound,
            undecodable: 0,
        }
    }

    pub fn inbound(
        &self,
    ) -> &crate::fabric_consistency::raft::ReplicaIngressPump<crate::fabric_consistency::raft::FastPathFrameSource>
    {
        &self.inbound
    }

    pub fn undecodable(&self) -> u64 {
        self.undecodable
    }
}

impl FastPathTransport for IrohFastPath {
    fn send_frame<'a>(&'a mut self, frame: &'a super::FastPathFrame) -> FastPathSendFuture<'a> {
        Box::pin(async move {
            let bytes = super::encode_frame(frame)?;
            self.outbound.send(&frame.to, &bytes).await.map(|_| ())
        })
    }

    fn receive_frame(&mut self) -> crate::failures::Result<Option<super::FastPathFrame>> {
        let Some(received) = self.inbound.try_next() else {
            return Ok(None);
        };
        match super::decode_frame(&received.payload) {
            Ok(frame) if frame.from == received.peer_id => Ok(Some(frame)),
            Ok(_) | Err(_) => {
                self.undecodable = self.undecodable.saturating_add(1);
                Ok(None)
            }
        }
    }
}
