//! Periodic compute offer publisher controller for one Aspen node.

use crate::observability::TelemetrySink;

/// Periodic 2-second compute offer publisher + reservation ledger controller for one Aspen node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeAgent {
    config: super::book::ComputeAgentConfig,
    ledger: super::book::ComputeReservationLedger,
}

impl ComputeAgent {
    /// Construct a new [`ComputeAgent`] with an empty reservation ledger.
    ///
    /// # Errors
    /// Returns [`Failure`] if `host_id` is empty or `publish_interval_ms == 0`.
    pub fn new(config: super::book::ComputeAgentConfig) -> crate::error::Result<Self> {
        if config.host_id.is_empty() || config.publish_interval_ms == 0 || config.offer_ttl_secs == 0 {
            return Err(crate::error::Failure::invalid_harness(
                "compute agent requires non-empty host_id and positive publish interval / TTL",
            ));
        }
        Ok(Self {
            config,
            ledger: super::book::ComputeReservationLedger::new(),
        })
    }

    /// Borrow the agent configuration.
    #[must_use]
    pub const fn config(&self) -> &super::book::ComputeAgentConfig {
        &self.config
    }

    /// Borrow the reservation ledger.
    #[must_use]
    pub const fn ledger(&self) -> &super::book::ComputeReservationLedger {
        &self.ledger
    }

    /// Mutably borrow the reservation ledger.
    pub fn ledger_mut(&mut self) -> &mut super::book::ComputeReservationLedger {
        &mut self.ledger
    }

    /// Returns `true` when the next periodic compute offer publication is due at `now_ms`.
    #[must_use]
    pub fn is_publish_due(&self, now_ms: u64) -> bool {
        match self.ledger.last_publish_ms() {
            None => true,
            Some(last_ms) => now_ms.saturating_sub(last_ms) >= self.config.publish_interval_ms,
        }
    }

    /// Snapshot current metrics for Prometheus exposition.
    #[must_use]
    pub fn metrics(&self) -> super::book::ComputeMetricsSnapshot {
        self.ledger.metrics(&self.config.host_id)
    }

    /// Run one periodic tick: reap expired reservations and, if the 2-second cadence has elapsed,
    /// invoke `probe_offer` and publish the new canonical offer while emitting structured
    /// telemetry.
    ///
    /// # Errors
    /// Returns [`Failure`] if probing or offer admission fails.
    pub fn tick_publish<F>(
        &mut self,
        now_ms: u64,
        sink: &dyn TelemetrySink,
        probe_offer: F,
    ) -> crate::error::Result<super::book::ComputeOfferPublishOutcome>
    where
        F: FnOnce(u64) -> crate::error::Result<molten_core::compute_capacity::Offer>,
    {
        let now_secs = now_ms / 1_000;
        let reaped = self.ledger.reap_expired(now_secs);
        if !reaped.is_empty() {
            sink.emit(
                &crate::observability::TelemetryEvent::new(
                    now_ms,
                    crate::observability::TelemetryLevel::Info,
                    "compute-agent",
                    "reservations_reaped",
                )
                .with_field("host_id", self.config.host_id.clone())
                .with_field("count", reaped.len().to_string()),
            )
            .map_err(crate::error::Failure::from)?;
        }

        if let Some(last_ms) = self.ledger.last_publish_ms() {
            let next_due_ms = last_ms.saturating_add(self.config.publish_interval_ms);
            if now_ms < next_due_ms {
                return Ok(super::book::ComputeOfferPublishOutcome::Skipped { next_due_ms });
            }
        }

        let offer = probe_offer(now_secs)?;
        if offer.host_id != self.config.host_id {
            return Err(crate::error::Failure::invalid_harness(format!(
                "probed offer host_id {} does not match compute agent host_id {}",
                offer.host_id, self.config.host_id
            )));
        }
        let revision = offer.revision;
        let pools = offer.pools.len();
        let views = offer.views.len();
        self.ledger.record_offer(offer, now_ms)?;

        sink.emit(
            &crate::observability::TelemetryEvent::new(
                now_ms,
                crate::observability::TelemetryLevel::Info,
                "compute-agent",
                "offer_published",
            )
            .with_field("host_id", self.config.host_id.clone())
            .with_field("revision", revision.to_string())
            .with_field("pools", pools.to_string())
            .with_field("views", views.to_string()),
        )
        .map_err(crate::error::Failure::from)?;

        debug_assert_eq!(self.ledger.last_publish_ms(), Some(now_ms));
        debug_assert!(self.ledger.metrics(&self.config.host_id).last_offer_revision == revision);
        Ok(super::book::ComputeOfferPublishOutcome::Published { revision, pools, views })
    }
}
