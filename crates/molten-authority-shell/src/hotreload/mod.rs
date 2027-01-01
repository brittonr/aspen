//! Shared synchronization state and latest-generation watcher for
//! [`crate::hot_reload::OperationalGrantHub`].

pub(crate) struct GrantHubState {
    pub(crate) grant_set: molten_capability_authority_core::cadence::ActiveOperationalGrantSet,
    pub(crate) policy: molten_capability_authority_core::hot_rotation::UcanHotRotationPolicy,
    pub(crate) min_epoch: u64,
    pub(crate) revoked_refs: std::collections::BTreeSet<String>,
    pub(crate) cluster_revocation_epoch: u64,
    pub(crate) watch_version: u64,
}

impl core::fmt::Debug for GrantHubState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GrantHubState")
            .field("grant_set", &self.grant_set)
            .field("policy", &self.policy)
            .field("min_epoch", &self.min_epoch)
            .field("revoked_refs", &self.revoked_refs)
            .field("cluster_revocation_epoch", &self.cluster_revocation_epoch)
            .field("watch_version", &self.watch_version)
            .finish()
    }
}

#[derive(Debug)]
pub(crate) struct WatchShared {
    pub(crate) startup_decision: molten_capability_authority_core::cadence::StartupProductionDecision,
    pub(crate) state: std::sync::Mutex<GrantHubState>,
    pub(crate) changed: std::sync::Condvar,
}

impl WatchShared {
    pub(crate) fn lock_state(&self) -> std::sync::MutexGuard<'_, GrantHubState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub(crate) const fn startup(&self) -> &molten_capability_authority_core::cadence::StartupProductionDecision {
        &self.startup_decision
    }
}

/// Zero-buffering latest-generation watcher subscribed to an
/// [`crate::hot_reload::OperationalGrantHub`].
///
/// Intermediate generations skipped between observations coalesce into the newest
/// [`ActiveOperationalGrantSet`], guaranteeing bounded O(1) memory per watcher.
// r[impl molten.authority.zero_downtime_hot_renewal]
// r[impl molten.node_runtime.in_place_credential_reload]
#[derive(Debug, Clone)]
pub struct OperationalGrantWatcher {
    pub(crate) shared: std::sync::Arc<WatchShared>,
    pub(crate) last_seen_version: u64,
}

impl OperationalGrantWatcher {
    #[must_use]
    pub fn latest(&self) -> molten_capability_authority_core::cadence::ActiveOperationalGrantSet {
        self.shared.lock_state().grant_set.clone()
    }

    #[must_use]
    pub fn startup_decision(&self) -> &molten_capability_authority_core::cadence::StartupProductionDecision {
        self.shared.startup()
    }

    #[must_use]
    pub fn has_changed(&self) -> bool {
        self.shared.lock_state().watch_version > self.last_seen_version
    }

    #[must_use]
    pub fn observe_latest(&mut self) -> molten_capability_authority_core::cadence::ActiveOperationalGrantSet {
        let guard = self.shared.lock_state();
        self.last_seen_version = guard.watch_version;
        guard.grant_set.clone()
    }

    #[must_use]
    pub fn try_recv_latest(&mut self) -> Option<molten_capability_authority_core::cadence::ActiveOperationalGrantSet> {
        let guard = self.shared.lock_state();
        if guard.watch_version <= self.last_seen_version {
            return None;
        }
        self.last_seen_version = guard.watch_version;
        Some(guard.grant_set.clone())
    }

    #[must_use]
    pub fn wait_for_change(&mut self) -> molten_capability_authority_core::cadence::ActiveOperationalGrantSet {
        let mut guard = self.shared.lock_state();
        while guard.watch_version <= self.last_seen_version {
            guard = match self.shared.changed.wait(guard) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
        self.last_seen_version = guard.watch_version;
        guard.grant_set.clone()
    }
}
