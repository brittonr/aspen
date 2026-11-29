pub struct Context {
    pub authorization: super::access::Authorization,
    pub source_gate: crate::node_runtime::ValidatedNodeSourceGate,
    pub health_path: String,
    pub instance_ref: String,
    pub native_run_ref: String,
    pub native_startup_ref: String,
    pub source_trust_ref: String,
    pub peer_probes: std::collections::BTreeMap<String, super::leader::PeerProbe>,
    pub transport_registration: crate::fabric_transport::IrohAdapter,
    /// When the start's pinned production approval expires (Unix seconds), if it pinned one.
    pub production_expires_at: Option<u64>,
}

impl Context {
    /// A service running under a pinned production approval fail-stops once the admitted wall
    /// clock reaches its expiry; a restart then refuses to pin the expired approval.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    pub(super) fn require_production_current(&self) -> crate::error::Result<()> {
        let Some(expires_at) = self.production_expires_at else {
            return Ok(());
        };
        let now = crate::live_reliability::authority::wall_clock_ms()? / MILLIS_PER_SECOND;
        if now >= expires_at {
            return Err(crate::error::Failure::invalid_harness(
                "production approval expired; coordination fail-stops until the operator renews it",
            ));
        }
        Ok(())
    }

    pub(super) fn require_current(&self, operation: &str) -> crate::error::Result<()> {
        self.authorization.require(operation)?;
        if !self.transport_registration.state().protocols.values().any(|protocol| {
            protocol.phase == crate::fabric_transport::ProtocolRegistrationPhase::Active
                && protocol.descriptor.generation == self.authorization.grant.generation()
        }) {
            return Err(crate::error::Failure::invalid_harness("coordination transport registration is not current"));
        }
        let actual = super::super::readiness::current::read_with_admitted_source(
            &self.authorization.root,
            &self.health_path,
            &self.source_gate,
            &self.source_trust_ref,
        )?;
        if actual.source_binding_ref != self.source_gate.binding_ref()
            || actual.run_ref != self.native_run_ref
            || actual.startup_ref != self.native_startup_ref
        {
            return Err(crate::error::Failure::invalid_harness(
                "native node generation or authenticated source changed",
            ));
        }
        Ok(())
    }
}

const MILLIS_PER_SECOND: u64 = 1000;
