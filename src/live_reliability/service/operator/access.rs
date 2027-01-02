/// Separately verified domain authority retained with its rooted currentness source.
pub struct Authorization {
    pub(in super::super) root: crate::node_state::DirectoryRoot,
    pub(in super::super) grant: super::super::super::authority::VerifiedGrant,
}

impl Authorization {
    pub fn load(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Self> {
        let grant = super::super::super::authority::load(root)?;
        Ok(Self {
            root: root.clone(),
            grant,
        })
    }
    pub fn grant(&self) -> &super::super::super::authority::VerifiedGrant {
        &self.grant
    }
    pub fn require(&self, operation: &str) -> crate::failures::Result<()> {
        self.grant.verify_current(&self.root)?;
        if !self.grant.allows(operation) {
            return Err(crate::failures::Failure::invalid_harness(format!("coordination grant denies {operation}")));
        }
        Ok(())
    }
    pub(in super::super) fn request(
        &self,
        request: &super::super::super::protocol::Request,
    ) -> crate::failures::Result<()> {
        let operation = match request.phase {
            super::super::super::protocol::Phase::Setup => "setup",
            super::super::super::protocol::Phase::Invoke => request
                .operation
                .as_ref()
                .and_then(|value| value.get("function"))
                .and_then(|value| value.as_str())
                .ok_or_else(|| crate::failures::Failure::invalid_harness("missing registry operation"))?,
            super::super::super::protocol::Phase::Recover => "recover",
            super::super::super::protocol::Phase::FinalRead => "final-read",
            super::super::super::protocol::Phase::Teardown => "teardown",
            super::super::super::protocol::Phase::Probe => "probe",
        };
        self.require(operation)?;
        if request.phase == super::super::super::protocol::Phase::Probe {
            return Ok(());
        }
        let invocation = request
            .authorization
            .as_ref()
            .ok_or_else(|| crate::failures::Failure::invalid_harness("authenticated client invocation required"))?;
        let mut unsigned = request.clone();
        unsigned.authorization = None;
        super::super::super::authority::verify_request(&self.grant, &unsigned, invocation)?;
        debug_assert!(self.grant.allows(operation));
        debug_assert!(unsigned.authorization.is_none());
        // Every node that admits the request, the executing term leader included, records the
        // replay marker durably before any effect; see `require_write_fence` for writes.
        super::super::super::authority::consume_nonce(&self.root, invocation)
    }

    pub(in super::super) fn validate_start(
        &self,
        input: &super::super::setup::launch::Startup,
    ) -> crate::failures::Result<()> {
        self.require("serve")?;
        let grant = self.grant.grant();
        let is_group_mismatch = grant.node_id != input.node_id
            || grant.group_ref != input.group.binding_ref
            || grant.membership_ref != input.membership.membership_ref;
        let is_endpoint_mismatch =
            grant.generation != input.group.service_generation || grant.endpoint != input.host.endpoint.to_string();
        let is_binding_mismatch = grant.source_binding_ref != input.source_gate.binding_ref()
            || grant.transport_session_ref != input.ingress.session_ref;
        if is_group_mismatch || is_endpoint_mismatch || is_binding_mismatch {
            return Err(crate::failures::Failure::invalid_harness(
                "coordination startup differs from signed domain grant",
            ));
        }
        Ok(())
    }
}
