//! Compute agent configuration, metrics snapshot, and reservation ledger.

/// Configuration for the node-local periodic compute offer publisher.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeAgentConfig {
    pub host_id: String,
    pub publish_interval_ms: u64,
    pub offer_ttl_secs: u64,
}

impl ComputeAgentConfig {
    /// Construct a default 2-second compute agent config for `host_id`.
    #[must_use]
    pub fn new(host_id: impl Into<String>) -> Self {
        Self {
            host_id: host_id.into(),
            publish_interval_ms: super::DEFAULT_OFFER_PUBLISH_INTERVAL_MS,
            offer_ttl_secs: super::DEFAULT_OFFER_TTL_SECS,
        }
    }
}

/// Host CPU and memory deductions derived from active reservations in
/// [`ComputeReservationLedger`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReservationDeductions {
    /// Logical host CPU cores reserved by active leases on this host.
    pub reserved_cpu_cores: u32,
    /// Host RAM in MiB (rounded up from claimed bytes) reserved by active leases on this host.
    pub reserved_memory_mib: u64,
}

/// Point-in-time compute-agent counters exported to [`crate::observability`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ComputeMetricsSnapshot {
    pub offers_published_total: u64,
    pub last_offer_revision: u64,
    pub pools_advertised: u64,
    pub views_advertised: u64,
    pub reservations_active: u64,
    pub reservations_reaped_total: u64,
}

/// Outcome of one [`super::ComputeAgent::tick_publish`] invocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ComputeOfferPublishOutcome {
    Published { revision: u64, pools: usize, views: usize },
    Skipped { next_due_ms: u64 },
}

/// Node-local compute offer & reservation ledger backed by
/// `molten_core::compute_capacity::CapacityState`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ComputeReservationLedger {
    state: molten_core::compute_capacity::CapacityState,
    offers_published_total: u64,
    reservations_reaped_total: u64,
    last_publish_ms: Option<u64>,
    last_offer_revision: u64,
    expiry_index: std::collections::BTreeMap<String, u64>,
}

impl ComputeReservationLedger {
    /// Create an empty reservation ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Borrow the underlying deterministic [`molten_core::compute_capacity::CapacityState`].
    #[must_use]
    pub const fn capacity_state(&self) -> &molten_core::compute_capacity::CapacityState {
        &self.state
    }

    /// Timestamp (ms) of the most recent published offer, if any.
    #[must_use]
    pub const fn last_publish_ms(&self) -> Option<u64> {
        self.last_publish_ms
    }

    /// Record a freshly probed canonical `molten.compute.offer.v1` in the ledger.
    ///
    /// # Errors
    /// Returns [`Failure`] if the offer fails core validation or monotonicity checks.
    pub fn record_offer(
        &mut self,
        offer: molten_core::compute_capacity::Offer,
        now_ms: u64,
    ) -> crate::error::Result<()> {
        let revision = offer.revision;
        let next = molten_core::compute_capacity::observe(&self.state, offer).map_err(|issue| {
            crate::error::Failure::invalid_harness(format!("compute agent offer rejected: {issue:?}"))
        })?;
        self.state = next;
        self.offers_published_total = self.offers_published_total.saturating_add(1);
        self.last_offer_revision = revision;
        self.last_publish_ms = Some(now_ms);
        Ok(())
    }

    /// Track an active reservation in the node-local ledger.
    ///
    /// # Errors
    /// Returns [`Failure`] if the ledger is at capacity or the allocation is malformed.
    pub fn record_reservation(
        &mut self,
        allocation: molten_core::compute_capacity::Allocation,
    ) -> crate::error::Result<()> {
        if allocation.schema != molten_core::compute_capacity::RESERVATION_SCHEMA {
            return Err(crate::error::Failure::invalid_harness(
                "reservation schema must be molten.compute.reservation.v1",
            ));
        }
        if !self.state.allocations.contains_key(&allocation.id)
            && self.state.allocations.len() >= super::MAX_LEDGER_RESERVATIONS
        {
            return Err(crate::error::Failure::invalid_harness("compute reservation ledger reached maximum capacity"));
        }
        self.expiry_index.insert(allocation.id.clone(), allocation.valid_until);
        self.state.allocations.insert(allocation.id.clone(), allocation);
        Ok(())
    }

    /// Remove an explicitly released reservation from the ledger.
    pub fn remove_reservation(&mut self, allocation_id: &str) -> Option<molten_core::compute_capacity::Allocation> {
        let _ = self.expiry_index.remove(allocation_id);
        self.state.allocations.remove(allocation_id)
    }

    /// Active reservation allocation IDs currently tracked for `host_id` in deterministic order.
    #[must_use]
    pub fn active_allocation_ids(&self, host_id: &str) -> Vec<String> {
        self.state
            .allocations
            .values()
            .filter(|alloc| alloc.host_id == host_id)
            .map(|alloc| alloc.id.clone())
            .collect()
    }

    /// Compute deterministic host CPU and RAM deductions from active reservations for `host_id`.
    #[must_use]
    pub fn host_reservation_deductions(&self, host_id: &str) -> ReservationDeductions {
        const BYTES_PER_MIB: u64 = 1_024 * 1_024;
        let mut reserved_ram_bytes: u64 = 0;
        let mut reserved_cpu_cores: u32 = 0;
        for alloc in self.state.allocations.values() {
            if alloc.host_id != host_id || alloc.status != molten_core::compute_capacity::ReservationStatus::Active {
                continue;
            }
            let mut has_explicit_cpu_claim = false;
            for claim in &alloc.claims {
                if claim.pool_id == "pool:host-ram" {
                    reserved_ram_bytes = reserved_ram_bytes.saturating_add(claim.quantity);
                } else if claim.pool_id == "pool:host-cpu" {
                    let clamped = claim.quantity.min(u64::from(u32::MAX));
                    if let Ok(cores) = u32::try_from(clamped) {
                        reserved_cpu_cores = reserved_cpu_cores.saturating_add(cores);
                    }
                    has_explicit_cpu_claim = true;
                }
            }
            if !has_explicit_cpu_claim && alloc.view_id == "view:host-cpu-ram" {
                reserved_cpu_cores = reserved_cpu_cores.saturating_add(1);
            }
        }
        let reserved_memory_mib = reserved_ram_bytes.div_ceil(BYTES_PER_MIB);
        debug_assert!(reserved_ram_bytes == 0 || reserved_memory_mib > 0);
        debug_assert!(self.state.allocations.len() <= super::MAX_LEDGER_RESERVATIONS);
        ReservationDeductions {
            reserved_cpu_cores,
            reserved_memory_mib,
        }
    }

    /// Reap all reservations whose `valid_until <= now_epoch_secs`, returning their allocation IDs
    /// in deterministic lexicographical order.
    pub fn reap_expired(&mut self, now_epoch_secs: u64) -> Vec<String> {
        let expired: Vec<String> = self
            .expiry_index
            .iter()
            .filter_map(|(id, &valid_until)| {
                if valid_until <= now_epoch_secs {
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();
        for id in &expired {
            let _ = self.expiry_index.remove(id);
            if let Some(mut alloc) = self.state.allocations.remove(id) {
                alloc.status = molten_core::compute_capacity::ReservationStatus::Released;
                if self.state.retired_allocations.len() >= super::MAX_LEDGER_RESERVATIONS {
                    let _ = self.state.retired_allocations.pop_front();
                }
                self.state.retired_allocations.push_back(alloc);
                self.reservations_reaped_total = self.reservations_reaped_total.saturating_add(1);
            }
        }
        debug_assert!(self.expiry_index.values().all(|&valid_until| valid_until > now_epoch_secs));
        debug_assert!(self.state.retired_allocations.len() <= super::MAX_LEDGER_RESERVATIONS);
        expired
    }

    /// Snapshot current compute-agent counters for observability exposition.
    #[must_use]
    pub fn metrics(&self, host_id: &str) -> ComputeMetricsSnapshot {
        let (pools_advertised, views_advertised) = self
            .state
            .offers
            .get(host_id)
            .map_or((0, 0), |offer| (offer.pools.len() as u64, offer.views.len() as u64));
        ComputeMetricsSnapshot {
            offers_published_total: self.offers_published_total,
            last_offer_revision: self.last_offer_revision,
            pools_advertised,
            views_advertised,
            reservations_active: self.state.allocations.len() as u64,
            reservations_reaped_total: self.reservations_reaped_total,
        }
    }
}
