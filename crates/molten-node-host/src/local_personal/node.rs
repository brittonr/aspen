//! Runtime lifecycle, `SO_PEERCRED` session delegation, verification, and cluster handoff for
//! [`LocalPersonalNode`].

/// Zero-ceremony single-node personal-vault host profile.
pub struct LocalPersonalNode {
    node_id: String,
    owner_uid: u32,
    session_ttl_ticks: u64,
    trust_root_secret: [u8; super::types::TRUST_ROOT_SECRET_BYTES],
    trust_root_ref: String,
    logical_tick: u64,
    next_session_nonce: u64,
    ledger_scope: crate::node_state::Scope,
    port_registry: molten_core::fabric::FabricPortRegistry,
    revoked_tokens: std::collections::BTreeSet<String>,
    startup_metrics: super::ColdStartMetrics,
}

impl std::fmt::Debug for LocalPersonalNode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LocalPersonalNode")
            .field("node_id", &self.node_id)
            .field("owner_uid", &self.owner_uid)
            .field("trust_root_ref", &self.trust_root_ref)
            .field("logical_tick", &self.logical_tick)
            .field("port_count", &self.port_registry.descriptors().len())
            .field("revoked_count", &self.revoked_tokens.len())
            .finish_non_exhaustive()
    }
}

impl LocalPersonalNode {
    /// Open or bootstrap a single-node personal-vault host profile under `root`.
    ///
    /// Performs zero Raft quorum wait, enforces strict `0600` permissions on the
    /// local UCAN trust root, validates all `fabric-port-descriptor-v1` entries
    /// fail-closed, and recovers any persisted logical tick monotonically.
    pub fn open(
        root: &crate::node_state::DirectoryRoot,
        config: super::LocalPersonalNodeConfig,
    ) -> crate::error::Result<Self> {
        let clock = cap_std::time::MonotonicClock::new(cap_std::ambient_authority());
        Self::open_with_clock(root, config, &clock)
    }

    /// Open or bootstrap a single-node personal-vault host profile under `root` using an explicit
    /// monotonic clock capability.
    pub fn open_with_clock(
        root: &crate::node_state::DirectoryRoot,
        config: super::LocalPersonalNodeConfig,
        clock: &cap_std::time::MonotonicClock,
    ) -> crate::error::Result<Self> {
        let started = clock.now();
        super::storage::validate_node_id(&config.node_id)?;
        if config.session_ttl_ticks == 0 {
            return Err(crate::error::Failure::invalid_harness(
                "local personal node session_ttl_ticks must be positive",
            ));
        }

        let port_registry =
            molten_core::fabric::build_fabric_port_registry(&config.port_descriptors).map_err(|issues| {
                crate::error::Failure::invalid_harness(format!(
                    "fabric-port-descriptor-v1 registry validation failed: {issues:?}"
                ))
            })?;

        let secrets_scope = root.secrets()?;
        let ledger_scope = root.ledger()?;
        let (trust_root_secret, trust_root_ref, bootstrapped_trust_root, detected_uid) =
            super::storage::load_or_bootstrap_trust_root(&secrets_scope)?;
        let owner_uid = match config.owner_uid {
            Some(uid) => uid,
            None => detected_uid.ok_or_else(|| {
                crate::error::Failure::classified(
                    crate::error::FailureClass::CapabilityUnavailable,
                    "unable to determine local personal node owner UID",
                )
            })?,
        };
        let (logical_tick, recovered_logical_tick) = super::storage::load_or_init_logical_tick(&ledger_scope)?;

        let startup_metrics = super::ColdStartMetrics {
            elapsed: clock.now().duration_since(started),
            bootstrapped_trust_root,
            recovered_logical_tick,
            raft_quorum_wait_ms: 0,
        };

        Ok(Self {
            node_id: config.node_id,
            owner_uid,
            session_ttl_ticks: config.session_ttl_ticks,
            trust_root_secret,
            trust_root_ref,
            logical_tick,
            next_session_nonce: 1,
            ledger_scope,
            port_registry,
            revoked_tokens: std::collections::BTreeSet::new(),
            startup_metrics,
        })
    }

    /// Node identifier.
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// Authorized local POSIX owner UID.
    pub fn owner_uid(&self) -> u32 {
        self.owner_uid
    }

    /// Canonical BLAKE3 reference of the `0600` local UCAN trust root.
    pub fn trust_root_ref(&self) -> &str {
        &self.trust_root_ref
    }

    /// Current deterministic single-node logical tick.
    pub fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    /// Admitted `fabric-port-descriptor-v1` registry shared with clustered hosts.
    pub fn port_registry(&self) -> &molten_core::fabric::FabricPortRegistry {
        &self.port_registry
    }

    /// Cold-start timing and bootstrap/recovery metrics.
    pub fn startup_metrics(&self) -> super::ColdStartMetrics {
        self.startup_metrics
    }

    /// Advance the deterministic single-node logical tick by 1 and persist it
    /// atomically so restarts never roll back logical time.
    pub fn advance_tick(&mut self) -> crate::error::Result<u64> {
        let next = self
            .logical_tick
            .checked_add(1)
            .ok_or_else(|| crate::error::Failure::invalid_harness("local personal node logical tick overflow"))?;
        super::storage::persist_logical_tick(&self.ledger_scope, next)?;
        self.logical_tick = next;
        Ok(next)
    }

    /// Delegate a short-lived session UCAN credential to a local Unix socket
    /// peer after reading and verifying kernel `SO_PEERCRED`.
    #[cfg(unix)]
    pub fn delegate_unix_peer(
        &mut self,
        stream: &std::os::unix::net::UnixStream,
        requirement: &molten_core::fabric::FabricPortRequirement,
        scopes: &[String],
    ) -> crate::error::Result<super::SessionUcanDelegation> {
        let cred = stream.peer_cred().map_err(|error| {
            crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("SO_PEERCRED lookup failed: {error}"),
            )
        })?;
        self.delegate_for_uid(cred.uid, requirement, scopes)
    }

    /// Delegate a short-lived session UCAN credential for an already-observed
    /// kernel peer UID (`SO_PEERCRED`). Fails closed if `peer_uid != owner_uid`,
    /// scopes are empty/excessive, or the requested port violates
    /// `fabric-port-descriptor-v1` admission rules.
    pub fn delegate_for_uid(
        &mut self,
        peer_uid: u32,
        requirement: &molten_core::fabric::FabricPortRequirement,
        scopes: &[String],
    ) -> crate::error::Result<super::SessionUcanDelegation> {
        if peer_uid != self.owner_uid {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("SO_PEERCRED UID {peer_uid} does not match local personal node owner UID {}", self.owner_uid),
            ));
        }
        let normalized_scopes = super::storage::normalize_scopes(scopes)?;
        let binding =
            molten_core::fabric::resolve_fabric_port_binding(&self.port_registry, requirement).map_err(|issues| {
                crate::error::Failure::invalid_harness(format!("fabric-port-descriptor-v1 binding refused: {issues:?}"))
            })?;

        let issued_at_tick = self.advance_tick()?;
        let expires_at_tick = issued_at_tick
            .checked_add(self.session_ttl_ticks)
            .ok_or_else(|| crate::error::Failure::invalid_harness("session UCAN expiry tick overflow"))?;
        let session_nonce = self.next_session_nonce;
        self.next_session_nonce = self
            .next_session_nonce
            .checked_add(1)
            .ok_or_else(|| crate::error::Failure::invalid_harness("session nonce overflow"))?;

        let token_ref = super::storage::compute_session_token_ref(&super::storage::SessionTokenInput {
            secret: &self.trust_root_secret,
            node_id: &self.node_id,
            bound_uid: peer_uid,
            binding: &binding,
            scopes: &normalized_scopes,
            issued_at_tick,
            expires_at_tick,
            session_nonce,
        })?;

        Ok(super::SessionUcanDelegation {
            token_ref,
            trust_root_ref: self.trust_root_ref.clone(),
            node_id: self.node_id.clone(),
            bound_uid: peer_uid,
            binding,
            scopes: normalized_scopes,
            issued_at_tick,
            expires_at_tick,
            session_nonce,
        })
    }

    /// Verify a presented [`SessionUcanDelegation`] fail-closed against the
    /// current logical tick, `SO_PEERCRED` peer UID, revocation set, and local
    /// `0600` trust root MAC.
    pub fn verify_session(&self, delegation: &super::SessionUcanDelegation, peer_uid: u32) -> crate::error::Result<()> {
        if delegation.trust_root_ref != self.trust_root_ref || delegation.node_id != self.node_id {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                "session UCAN trust root or node id mismatch",
            ));
        }
        if delegation.bound_uid != peer_uid || peer_uid != self.owner_uid {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("session UCAN UID mismatch: bound {}, peer {peer_uid}", delegation.bound_uid),
            ));
        }
        if self.revoked_tokens.contains(&delegation.token_ref) {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                "session UCAN credential has been revoked",
            ));
        }
        if self.logical_tick < delegation.issued_at_tick || self.logical_tick >= delegation.expires_at_tick {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!(
                    "session UCAN expired or not yet valid at logical tick {} (valid {}..{})",
                    self.logical_tick, delegation.issued_at_tick, delegation.expires_at_tick
                ),
            ));
        }
        let expected = super::storage::compute_session_token_ref(&super::storage::SessionTokenInput {
            secret: &self.trust_root_secret,
            node_id: &self.node_id,
            bound_uid: delegation.bound_uid,
            binding: &delegation.binding,
            scopes: &delegation.scopes,
            issued_at_tick: delegation.issued_at_tick,
            expires_at_tick: delegation.expires_at_tick,
            session_nonce: delegation.session_nonce,
        })?;
        if expected != delegation.token_ref {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                "session UCAN token verification failed",
            ));
        }
        Ok(())
    }

    /// Revoke a previously delegated session UCAN token immediately.
    pub fn revoke_session(&mut self, token_ref: &str) {
        self.revoked_tokens.insert(token_ref.to_owned());
    }

    /// Emit a canonical upgrade handoff binding this node's exact admitted
    /// `fabric-port-descriptor-v1` contracts to an operator-signed cluster
    /// `service-host-trust` reference.
    pub fn export_cluster_upgrade_handoff(
        &self,
        cluster_trust_ref: &str,
    ) -> crate::error::Result<super::ClusterUpgradeHandoff> {
        if !molten_core::protocol_oracle::is_content_ref(cluster_trust_ref) {
            return Err(crate::error::Failure::invalid_harness("cluster_trust_ref must be a canonical blake3 ref"));
        }
        let descriptors = self.port_registry.descriptors().to_vec();
        let mut payload = super::storage::FramedPayload::new();
        payload.push_field(self.node_id.as_bytes())?;
        payload.push_field(self.trust_root_ref.as_bytes())?;
        payload.push_field(cluster_trust_ref.as_bytes())?;
        payload.push_raw(&self.logical_tick.to_be_bytes());
        for descriptor in &descriptors {
            payload.push_field(descriptor.port_id.as_bytes())?;
            payload.push_field(descriptor.version.as_bytes())?;
            payload.push_field(descriptor.implementation_profile.as_bytes())?;
        }
        let handoff_ref =
            molten_core::protocol_oracle::domain_ref(super::types::UPGRADE_HANDOFF_DOMAIN, payload.as_bytes());
        Ok(super::ClusterUpgradeHandoff {
            handoff_ref,
            node_id: self.node_id.clone(),
            prior_local_trust_root_ref: self.trust_root_ref.clone(),
            cluster_trust_ref: cluster_trust_ref.to_owned(),
            logical_tick: self.logical_tick,
            descriptors,
        })
    }
}
