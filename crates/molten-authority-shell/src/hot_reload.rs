//! In-place operational UCAN grant hot-reload hub with latest-generation zero-buffering watch
//! propagation and immutable once-per-start [`StartupProductionDecision`].
// r[impl molten.authority.zero_downtime_hot_renewal]
// r[impl molten.node_runtime.in_place_credential_reload]

pub use molten_capability_authority_core::cadence::ActiveOperationalGrantSet;
pub use molten_capability_authority_core::cadence::HotRotationSwapInput;
pub use molten_capability_authority_core::cadence::OperationalEffectAdmissionInput;
pub use molten_capability_authority_core::cadence::OperationalEffectDecision;
pub use molten_capability_authority_core::cadence::OperationalEffectDenial;
pub use molten_capability_authority_core::cadence::OperationalGrantFsmReport;
pub use molten_capability_authority_core::cadence::OperationalGrantState;
pub use molten_capability_authority_core::cadence::StartupProductionDecision;
pub use molten_capability_authority_core::cadence::StartupProductionDecisionInput;
pub use molten_capability_authority_core::cadence::StartupProductionOutcome;
pub use molten_capability_authority_core::cadence::admit_operational_effect;
pub use molten_capability_authority_core::cadence::apply_operational_grant_swap;
pub use molten_capability_authority_core::cadence::evaluate_operational_grant_fsm;

/// Maximum number of revoked target references retained by one [`OperationalGrantHub`].
pub const MAX_HUB_REVOKED_REFS: usize = 8_192;

#[derive(Debug, Clone)]
struct GrantHubState {
    grant_set: ActiveOperationalGrantSet,
    policy: molten_capability_authority_core::hot_rotation::UcanHotRotationPolicy,
    min_epoch: u64,
    revoked_refs: std::collections::BTreeSet<String>,
    cluster_revocation_epoch: u64,
    watch_version: u64,
}

#[derive(Debug)]
struct WatchShared {
    startup_decision: StartupProductionDecision,
    state: std::sync::RwLock<GrantHubState>,
    changed: std::sync::Condvar,
    wait_lock: std::sync::Mutex<u64>,
}

impl WatchShared {
    fn read_state(&self) -> std::sync::RwLockReadGuard<'_, GrantHubState> {
        match self.state.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn write_state(&self) -> std::sync::RwLockWriteGuard<'_, GrantHubState> {
        match self.state.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    const fn startup(&self) -> &StartupProductionDecision {
        &self.startup_decision
    }
}

/// Zero-buffering latest-generation watcher subscribed to an [`OperationalGrantHub`].
///
/// Intermediate generations skipped between observations coalesce into the newest
/// [`ActiveOperationalGrantSet`], guaranteeing bounded O(1) memory per watcher.
// r[impl molten.authority.zero_downtime_hot_renewal]
// r[impl molten.node_runtime.in_place_credential_reload]
#[derive(Debug, Clone)]
pub struct OperationalGrantWatcher {
    shared: std::sync::Arc<WatchShared>,
    last_seen_version: u64,
}

impl OperationalGrantWatcher {
    #[must_use]
    pub fn latest(&self) -> ActiveOperationalGrantSet {
        self.shared.read_state().grant_set.clone()
    }

    #[must_use]
    pub fn startup_decision(&self) -> &StartupProductionDecision {
        self.shared.startup()
    }

    #[must_use]
    pub fn has_changed(&self) -> bool {
        self.shared.read_state().watch_version > self.last_seen_version
    }

    #[must_use]
    pub fn observe_latest(&mut self) -> ActiveOperationalGrantSet {
        let guard = self.shared.read_state();
        self.last_seen_version = guard.watch_version;
        guard.grant_set.clone()
    }

    #[must_use]
    pub fn try_recv_latest(&mut self) -> Option<ActiveOperationalGrantSet> {
        let guard = self.shared.read_state();
        if guard.watch_version <= self.last_seen_version {
            return None;
        }
        self.last_seen_version = guard.watch_version;
        Some(guard.grant_set.clone())
    }

    #[must_use]
    pub fn wait_for_change(&mut self) -> ActiveOperationalGrantSet {
        {
            let mut version_guard = match self.shared.wait_lock.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            while *version_guard <= self.last_seen_version {
                version_guard = match self.shared.changed.wait(version_guard) {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }
        }
        self.observe_latest()
    }
}

/// Live in-place operational UCAN grant hot-reload hub decoupled from the immutable once-per-start
/// [`StartupProductionDecision`].
// r[impl molten.authority.zero_downtime_hot_renewal]
// r[impl molten.node_runtime.in_place_credential_reload]
#[derive(Debug, Clone)]
pub struct OperationalGrantHub {
    shared: std::sync::Arc<WatchShared>,
}

impl OperationalGrantHub {
    /// Construct a new live operational grant hub with an immutable once-per-start
    /// [`StartupProductionDecision`].
    ///
    /// # Errors
    /// Returns [`HotRotationDenial`] if `policy` or `initial_grant` is structurally invalid.
    pub fn new(
        initial_grant: molten_capability_authority_core::hot_rotation::UcanGrantState,
        startup_decision: StartupProductionDecision,
        policy: molten_capability_authority_core::hot_rotation::UcanHotRotationPolicy,
        now_secs: u64,
    ) -> core::result::Result<Self, molten_capability_authority_core::hot_rotation::HotRotationDenial> {
        let empty_revocations = std::collections::BTreeSet::new();
        let initial_check =
            evaluate_operational_grant_fsm(&molten_capability_authority_core::hot_rotation::HotRotationEvalInput {
                grant: &initial_grant,
                policy: &policy,
                now_secs,
                min_epoch: initial_grant.epoch,
                revoked_refs: &empty_revocations,
                cluster_revocation_epoch: initial_grant.revocation_epoch,
            });
        if let Some(
            denial @ (molten_capability_authority_core::hot_rotation::HotRotationDenial::InvalidPolicy(_)
            | molten_capability_authority_core::hot_rotation::HotRotationDenial::InvalidGrant(_)),
        ) = initial_check.denial
        {
            return Err(denial);
        }

        let min_epoch = initial_grant.epoch;
        let cluster_revocation_epoch = initial_grant.revocation_epoch;
        let grant_set = ActiveOperationalGrantSet::initial(initial_grant, startup_decision.clone());

        Ok(Self {
            shared: std::sync::Arc::new(WatchShared {
                startup_decision,
                state: std::sync::RwLock::new(GrantHubState {
                    grant_set,
                    policy,
                    min_epoch,
                    revoked_refs: std::collections::BTreeSet::new(),
                    cluster_revocation_epoch,
                    watch_version: 1,
                }),
                changed: std::sync::Condvar::new(),
                wait_lock: std::sync::Mutex::new(1),
            }),
        })
    }

    #[must_use]
    pub fn startup_decision(&self) -> &StartupProductionDecision {
        self.shared.startup()
    }

    #[must_use]
    pub fn subscribe(&self) -> OperationalGrantWatcher {
        OperationalGrantWatcher {
            shared: std::sync::Arc::clone(&self.shared),
            last_seen_version: self.shared.read_state().watch_version,
        }
    }

    #[must_use]
    pub fn current_grant_set(&self) -> ActiveOperationalGrantSet {
        self.shared.read_state().grant_set.clone()
    }

    #[must_use]
    pub fn watch_version(&self) -> u64 {
        self.shared.read_state().watch_version
    }

    #[must_use]
    pub fn evaluate_fsm(&self, now_secs: u64) -> OperationalGrantFsmReport {
        let guard = self.shared.read_state();
        evaluate_operational_grant_fsm(&molten_capability_authority_core::hot_rotation::HotRotationEvalInput {
            grant: guard.grant_set.active_grant(),
            policy: &guard.policy,
            now_secs,
            min_epoch: guard.min_epoch,
            revoked_refs: &guard.revoked_refs,
            cluster_revocation_epoch: guard.cluster_revocation_epoch,
        })
    }

    /// Perform an atomic in-place operational grant swap against `expected_plan`, publishing the
    /// new generation to all watchers without altering [`StartupProductionDecision`].
    ///
    /// # Errors
    /// Returns [`HotRotationDenial`] fail-closed without mutating the active grant set.
    pub fn reload_grant_with_plan(
        &self,
        expected_plan: &molten_capability_authority_core::hot_rotation::UcanHotRotationPlan,
        next_grant: molten_capability_authority_core::hot_rotation::UcanGrantState,
        now_secs: u64,
    ) -> core::result::Result<
        ActiveOperationalGrantSet,
        molten_capability_authority_core::hot_rotation::HotRotationDenial,
    > {
        let (swapped, new_version) = {
            let mut guard = self.shared.write_state();
            let swapped = apply_operational_grant_swap(HotRotationSwapInput {
                current: &guard.grant_set,
                expected_plan,
                next_grant,
                policy: &guard.policy,
                now_secs,
                revoked_refs: &guard.revoked_refs,
            })?;
            debug_assert_eq!(swapped.startup_decision(), self.startup_decision());
            guard.min_epoch = swapped.active_grant().epoch;
            guard.cluster_revocation_epoch =
                guard.cluster_revocation_epoch.max(swapped.active_grant().revocation_epoch);
            guard.grant_set = swapped.clone();
            guard.watch_version = guard.watch_version.saturating_add(1);
            (swapped, guard.watch_version)
        };
        self.notify_version(new_version);
        Ok(swapped)
    }

    /// Evaluate the current grant's renewal window at `now_secs` and rotate in place.
    ///
    /// # Errors
    /// Returns [`HotRotationDenial`] if outside the renewal window, expired, revoked, or invalid.
    pub fn rotate_in_place_from_window(
        &self,
        next_grant: molten_capability_authority_core::hot_rotation::UcanGrantState,
        now_secs: u64,
    ) -> core::result::Result<
        ActiveOperationalGrantSet,
        molten_capability_authority_core::hot_rotation::HotRotationDenial,
    > {
        let report = self.evaluate_fsm(now_secs);
        if let Some(denial) = report.denial {
            return Err(denial);
        }
        let plan = report.rotation_plan.ok_or(
            molten_capability_authority_core::hot_rotation::HotRotationDenial::InvalidGrant(
                "operational grant is not currently inside its hot-rotation renewal window",
            ),
        )?;
        self.reload_grant_with_plan(&plan, next_grant, now_secs)
    }

    /// Immediately revoke a grant, subject, issuer, or parent reference and notify all watchers.
    pub fn revoke_ref(&self, target_ref: impl Into<String>) -> u64 {
        let new_version = {
            let mut guard = self.shared.write_state();
            let target = target_ref.into();
            if !target.is_empty() && guard.revoked_refs.len() < MAX_HUB_REVOKED_REFS {
                guard.revoked_refs.insert(target);
            }
            guard.cluster_revocation_epoch = guard.cluster_revocation_epoch.saturating_add(1);
            guard.watch_version = guard.watch_version.saturating_add(1);
            guard.watch_version
        };
        self.notify_version(new_version);
        new_version
    }

    /// Admit or deny a protected effect request against the current operational grant and the
    /// immutable once-per-start [`StartupProductionDecision`].
    #[must_use]
    pub fn admit_effect(&self, requested_scope: &str, now_secs: u64) -> OperationalEffectDecision {
        let guard = self.shared.read_state();
        admit_operational_effect(&OperationalEffectAdmissionInput {
            grant_set: &guard.grant_set,
            policy: &guard.policy,
            requested_scope,
            now_secs,
            min_epoch: guard.min_epoch,
            revoked_refs: &guard.revoked_refs,
            cluster_revocation_epoch: guard.cluster_revocation_epoch,
        })
    }

    fn notify_version(&self, new_version: u64) {
        let mut version_guard = match self.shared.wait_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *version_guard = new_version;
        self.shared.changed.notify_all();
    }
}
