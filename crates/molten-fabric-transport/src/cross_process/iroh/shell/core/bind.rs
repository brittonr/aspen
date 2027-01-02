use super::*;

impl Listener {
    /// Retire the one session a dropped poll left counted, returning 0 or 1. A poll marks its
    /// session in flight once it counts it and clears the mark when it completes, so the mark
    /// survives only when the poll future was dropped mid-exchange (an ingress shutdown while a
    /// peer is mid-exchange or already gone). Any other counted session is a leak: it stays counted
    /// and drain still refuses.
    // r[impl molten.fabric_transport.cross_process_listener]
    pub fn retire_abandoned_sessions(&mut self) -> molten_node_host::error::Result<u64> {
        if !std::mem::take(&mut self.in_flight_session) {
            return Ok(0);
        }
        self.finish_listener_session()?;
        Ok(1)
    }

    pub(in crate::cross_process::quic) fn mark_session_in_flight(&mut self) {
        self.in_flight_session = true;
        #[cfg(any(test, feature = "test-fixtures"))]
        self.accepted_sessions_probe
            .store(self.state.accepted_sessions, std::sync::atomic::Ordering::Release);
    }

    /// Test support: a shared view of `accepted_sessions` as of the latest poll to count a session,
    /// so a test can wait for a pump-owned poll to reach its session.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn accepted_sessions_probe(&self) -> std::sync::Arc<std::sync::atomic::AtomicU64> {
        std::sync::Arc::clone(&self.accepted_sessions_probe)
    }

    // r[impl molten.fabric_transport.cross_process_listener]
    pub async fn drain_and_close(
        mut self,
        reason: ListenerDrainReason,
    ) -> molten_node_host::error::Result<ListenerCleanup> {
        self.state =
            apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::BeginDrain { reason })
                .map_err(|issues| validation_error("cross-process listener drain", &issues))?
                .next;
        self.close_draining(reason).await
    }

    pub(in crate::cross_process::quic) async fn close_draining(
        mut self,
        reason: ListenerDrainReason,
    ) -> molten_node_host::error::Result<ListenerCleanup> {
        if self.state.active_sessions != 0 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "cross-process listener drain requires all sessions to be terminal",
            ));
        }
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::Close)
            .map_err(|issues| validation_error("cross-process listener close", &issues))?
            .next;
        self.endpoint.close().await;
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::BeginCleanup)
            .map_err(|issues| validation_error("cross-process listener cleanup", &issues))?
            .next;
        let cleanup_evidence_ref = cleanup_ref(
            CleanupIdentityRefs {
                identity_ref: &self.state.identity.listener_identity_ref,
                descriptor_ref: &self.endpoint_artifact.descriptor_ref,
            },
            self.protocol.generation,
        );
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::CompleteCleanup {
            cleanup_evidence_ref: cleanup_evidence_ref.clone(),
        })
        .map_err(|issues| validation_error("cross-process listener cleanup completion", &issues))?
        .next;
        debug_assert_eq!(self.state.active_sessions, 0);
        debug_assert!(!cleanup_evidence_ref.is_empty());
        Ok(ListenerCleanup {
            listener_identity_ref: self.state.identity.listener_identity_ref.clone(),
            descriptor_ref: self.endpoint_artifact.descriptor_ref.clone(),
            generation: self.protocol.generation,
            drain_reason: reason,
            terminal_class: self.state.terminal_class.unwrap_or(ListenerTerminalClass::Clean),
            cleanup_evidence_ref,
        })
    }

    pub(in crate::cross_process::quic) fn finish_listener_session(&mut self) -> molten_node_host::error::Result<()> {
        self.state = apply_cross_process_listener_command(&self.state, &CrossProcessListenerCommand::SessionTerminal {
            callback_generation: self.protocol.generation,
        })
        .map_err(|issues| validation_error("cross-process listener session terminal", &issues))?
        .next;
        Ok(())
    }
}

/// Operator admission of one production unicast listener bind: a live-service deployment names this
/// node's exact unicast IP and port and the admission reference evidence records. It is the only
/// production route past the default loopback-only capability.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnicastBindAdmission {
    pub bind_addr: std::net::SocketAddr,
    pub admission_ref: String,
}

/// How an endpoint's bound address was admitted, derived from the address itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BindClass {
    Loopback,
    AdmittedUnicast,
    GuestUnicast,
    /// A non-loopback bind outside this capability's unicast admission (for example a
    /// direct-profile acceptor, which does not use this capability's bind gate).
    UnadmittedUnicast,
}

/// In-memory listener and client bind evidence: the class and, for an operator admission, its
/// reference. It is not serialized into run evidence.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BindEvidence {
    pub address: std::net::SocketAddr,
    pub class: BindClass,
    pub admission_ref: Option<String>,
}

impl EndpointCapability {
    // r[impl molten.fabric_transport.live_service_unicast_bind]
    /// Extend this capability to exactly the admitted unicast socket. The socket must be an
    /// exportable unicast hint (`ip_hint_domain`, so no scope id or flow label); unspecified,
    /// multicast, 255.255.255.255, link-local, scoped, loopback and IPv4-mapped addresses, port 0
    /// and a second unicast admission deny. Crate-internal: the signed service transport
    /// configuration (`Transport::admitted`) is its only non-test caller.
    pub fn with_admitted_unicast_bind(self, admission: &UnicastBindAdmission) -> molten_node_host::error::Result<Self> {
        molten_preserves_shell::validate_content_ref(&admission.admission_ref)?;
        if let Err(issue) = crate::admit_ip_hint(&admission.bind_addr) {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "admitted unicast bind is not an exportable address: {}",
                issue.as_str()
            )));
        }
        if admission.bind_addr.port() == 0 {
            return Err(molten_node_host::error::Failure::invalid_harness("admitted unicast bind needs a fixed port"));
        }
        self.extend_unicast(UnicastBind {
            ip: admission.bind_addr.ip(),
            listener_port: Some(admission.bind_addr.port()),
            admission_ref: Some(admission.admission_ref.clone()),
        })
    }

    /// The evidence of binding `address` with this capability.
    pub fn bind_evidence(&self, address: std::net::SocketAddr) -> BindEvidence {
        let unicast = self.unicast_bind.as_ref().filter(|bind| bind.ip == address.ip());
        let class = if address.ip().is_loopback() {
            BindClass::Loopback
        } else {
            match unicast {
                None => BindClass::UnadmittedUnicast,
                Some(bind) if bind.admission_ref.is_some() => BindClass::AdmittedUnicast,
                Some(_) => BindClass::GuestUnicast,
            }
        };
        BindEvidence {
            address,
            class,
            admission_ref: unicast.and_then(|bind| bind.admission_ref.clone()),
        }
    }
}

impl Listener {
    /// How this listener's bound address was admitted.
    pub fn bind_evidence(&self) -> &BindEvidence {
        &self.bind
    }
}

impl ClientEndpoint {
    /// How this client's bound address was admitted.
    pub fn bind_evidence(&self) -> BindEvidence {
        self.capability.bind_evidence(self.bind_addr)
    }
}
