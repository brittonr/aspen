//! Runtime lifecycle, `SO_PEERCRED` session delegation, verification, and cluster handoff for
//! [`LocalPersonalInstance`].

/// Zero-ceremony single-node personal-vault host profile.
pub struct LocalPersonalInstance {
    pub(super) node_id: String,
    pub(super) owner_uid: u32,
    pub(super) session_ttl_ticks: u64,
    pub(super) trust_root_secret: [u8; super::types::TRUST_ROOT_SECRET_BYTES],
    pub(super) trust_root_ref: String,
    pub(super) logical_tick: u64,
    pub(super) next_session_nonce: u64,
    ledger_scope: crate::node_state::Scope,
    pub(super) port_registry: molten_core::fabric::FabricPortRegistry,
    pub(super) revoked_tokens: std::collections::BTreeSet<String>,
    startup_metrics: super::ColdStartMetrics,
}

impl std::fmt::Debug for LocalPersonalInstance {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LocalPersonalInstance")
            .field("node_id", &self.node_id)
            .field("owner_uid", &self.owner_uid)
            .field("trust_root_ref", &self.trust_root_ref)
            .field("logical_tick", &self.logical_tick)
            .field("port_count", &self.port_registry.descriptors().len())
            .field("revoked_count", &self.revoked_tokens.len())
            .finish_non_exhaustive()
    }
}

impl LocalPersonalInstance {
    /// Open or bootstrap a single-node personal-vault host profile under `root`.
    ///
    /// Performs zero Raft quorum wait, enforces strict `0600` permissions on the
    /// local UCAN trust root, validates all `fabric-port-descriptor-v1` entries
    /// fail-closed, and recovers any persisted logical tick monotonically.
    pub fn open(
        root: &crate::node_state::DirectoryRoot,
        config: super::LocalPersonalConfig,
    ) -> crate::error::Result<Self> {
        let clock = cap_std::time::MonotonicClock::new(cap_std::ambient_authority());
        Self::open_with_clock(root, config, &clock)
    }

    /// Open or bootstrap a single-node personal-vault host profile under `root` using an explicit
    /// monotonic clock capability.
    pub fn open_with_clock(
        root: &crate::node_state::DirectoryRoot,
        config: super::LocalPersonalConfig,
        clock: &cap_std::time::MonotonicClock,
    ) -> crate::error::Result<Self> {
        let started = clock.now();
        super::storage::validate_instance_id(&config.node_id)?;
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

        debug_assert!(logical_tick >= 1);
        debug_assert!(!trust_root_ref.is_empty());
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
}
