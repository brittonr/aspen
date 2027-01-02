pub struct Context {
    pub authorization: super::super::operator::access::Authorization,
    pub source_gate: crate::kernel::ValidatedNodeSourceGate,
    pub health_path: String,
    pub instance_ref: String,
    pub native_run_ref: String,
    pub native_startup_ref: String,
    pub source_trust_ref: String,
    pub peer_probes: std::collections::BTreeMap<String, super::super::runner::leader::PeerProbe>,
    pub transport_registration: crate::fabric_transport::IrohAdapter,
    /// Whether this start pinned a production admission for its declared environment.
    pub is_production_pinned: bool,
}

impl Context {
    pub(in super::super) fn require_current(&self, operation: &str) -> crate::failures::Result<()> {
        self.authorization.require(operation)?;
        if !self.transport_registration.state().protocols.values().any(|protocol| {
            protocol.phase == crate::fabric_transport::ProtocolRegistrationPhase::Active
                && protocol.descriptor.generation == self.authorization.grant.generation()
        }) {
            return Err(crate::failures::Failure::invalid_harness(
                "coordination transport registration is not current",
            ));
        }
        let actual = super::super::super::readiness::current::read_with_admitted_source(
            &self.authorization.root,
            super::super::super::readiness::current::SourceExpectation {
                health_path: &self.health_path,
                source: &self.source_gate,
                expected_trust_ref: &self.source_trust_ref,
            },
        )?;
        if actual.source_binding_ref != self.source_gate.binding_ref()
            || actual.run_ref != self.native_run_ref
            || actual.startup_ref != self.native_startup_ref
        {
            return Err(crate::failures::Failure::invalid_harness(
                "native node generation or authenticated source changed",
            ));
        }
        debug_assert_eq!(actual.run_ref, self.native_run_ref);
        debug_assert_eq!(actual.startup_ref, self.native_startup_ref);
        Ok(())
    }
}
