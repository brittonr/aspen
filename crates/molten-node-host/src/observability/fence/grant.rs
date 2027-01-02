//! Shared atomic grant-generation fence consulted at every `molten/observe/1` frame release and
//! flight-recorder capsule seal.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]

/// Authenticated grant presentation for opening an observation stream or sealing a capsule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserveGrant {
    pub grant_id: String,
    pub scope: String,
    pub generation: u64,
    pub expires_at_ms: u64,
}

/// Fail-closed error returned on unauthorized observation, revocation, or slow-watcher eviction.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ObserveStreamError {
    MissingGrant,
    UnauthorizedScope {
        required: &'static str,
        actual: String,
    },
    GrantRevoked {
        grant_id: String,
    },
    GrantGenerationStale {
        bound_generation: u64,
        current_generation: u64,
    },
    GrantExpired {
        expires_at_ms: u64,
        now_ms: u64,
    },
    SlowWatcherEvicted {
        subscriber_id: u64,
        max_frames: usize,
    },
    StreamTerminated,
    UnknownSubscriber(u64),
}

impl core::fmt::Display for ObserveStreamError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingGrant => f.write_str("molten/observe/1 requires an authenticated grant"),
            Self::UnauthorizedScope { required, actual } => {
                write!(f, "observation grant scope `{actual}` does not authorize `{required}`")
            }
            Self::GrantRevoked { grant_id } => write!(f, "observation grant `{grant_id}` has been revoked"),
            Self::GrantGenerationStale {
                bound_generation,
                current_generation,
            } => write!(f, "observation grant generation {bound_generation} superseded by {current_generation}"),
            Self::GrantExpired { expires_at_ms, now_ms } => {
                write!(f, "observation grant expired at {expires_at_ms}ms (now {now_ms}ms)")
            }
            Self::SlowWatcherEvicted {
                subscriber_id,
                max_frames,
            } => write!(f, "slow observer {subscriber_id} evicted after exceeding {max_frames}-frame queue bound"),
            Self::StreamTerminated => f.write_str("observation stream has already terminated"),
            Self::UnknownSubscriber(id) => write!(f, "unknown observation subscriber {id}"),
        }
    }
}

impl core::error::Error for ObserveStreamError {}

#[derive(Debug, Clone)]
struct FenceState {
    current_generation: u64,
    revoked_grants: std::collections::BTreeSet<String>,
}

/// Shared atomic grant-generation fence consulted at every frame release and capsule seal.
#[derive(Debug, Clone)]
pub struct ObserveGrantFence {
    inner: std::sync::Arc<std::sync::RwLock<FenceState>>,
}

impl Default for ObserveGrantFence {
    fn default() -> Self {
        Self::new(1)
    }
}

impl ObserveGrantFence {
    #[must_use]
    pub fn new(initial_generation: u64) -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::RwLock::new(FenceState {
                current_generation: initial_generation.max(1),
                revoked_grants: std::collections::BTreeSet::new(),
            })),
        }
    }

    #[must_use]
    pub fn current_generation(&self) -> u64 {
        match self.inner.read() {
            Ok(guard) => guard.current_generation,
            Err(poisoned) => poisoned.into_inner().current_generation,
        }
    }

    /// Immediately revoke `grant_id` and bump the current generation so every queued frame release
    /// and capsule seal fails closed immediately.
    pub fn revoke_grant(&self, grant_id: impl Into<String>) -> u64 {
        let mut guard = match self.inner.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.revoked_grants.insert(grant_id.into());
        guard.current_generation = guard.current_generation.saturating_add(1);
        guard.current_generation
    }

    /// Advance the active grant generation in place.
    pub fn advance_generation(&self) -> u64 {
        let mut guard = match self.inner.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.current_generation = guard.current_generation.saturating_add(1);
        guard.current_generation
    }

    #[must_use]
    pub fn is_grant_revoked(&self, grant_id: &str) -> bool {
        let guard = match self.inner.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.revoked_grants.contains(grant_id)
    }

    /// Verify a grant atomically at subscribe, frame-release, or capsule-seal boundary.
    ///
    /// # Errors
    /// Returns [`ObserveStreamError`] fail-closed if revoked, stale generation, expired, or wrong
    /// scope.
    pub fn verify_grant(
        &self,
        grant: &ObserveGrant,
        required_scope: &'static str,
        now_ms: u64,
    ) -> Result<u64, ObserveStreamError> {
        if grant.scope != required_scope {
            return Err(ObserveStreamError::UnauthorizedScope {
                required: required_scope,
                actual: grant.scope.clone(),
            });
        }
        if now_ms >= grant.expires_at_ms {
            return Err(ObserveStreamError::GrantExpired {
                expires_at_ms: grant.expires_at_ms,
                now_ms,
            });
        }
        let guard = match self.inner.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.revoked_grants.contains(&grant.grant_id) {
            return Err(ObserveStreamError::GrantRevoked {
                grant_id: grant.grant_id.clone(),
            });
        }
        if grant.generation != guard.current_generation {
            return Err(ObserveStreamError::GrantGenerationStale {
                bound_generation: grant.generation,
                current_generation: guard.current_generation,
            });
        }
        debug_assert_eq!(grant.scope, required_scope);
        debug_assert!(now_ms < grant.expires_at_ms);
        Ok(guard.current_generation)
    }
}
