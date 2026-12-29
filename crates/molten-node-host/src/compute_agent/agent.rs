//! Periodic compute offer publisher controller for one Aspen node.

use super::ledger::ComputeAgentConfig;
use super::ledger::ComputeMetricsSnapshot;
use super::ledger::ComputeOfferPublishOutcome;
use super::ledger::ComputeReservationLedger;
use crate::error::Failure;
use crate::error::Result;
use crate::observability::TelemetryEvent;
use crate::observability::TelemetryLevel;
use crate::observability::TelemetrySink;

/// Periodic 2-second compute offer publisher + reservation ledger controller for one Aspen node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeAgent {
    config: ComputeAgentConfig,
    ledger: ComputeReservationLedger,
}

impl ComputeAgent {
    /// Construct a new [`ComputeAgent`] with an empty reservation ledger.
    ///
    /// # Errors
    /// Returns [`Failure`] if `host_id` is empty or `publish_interval_ms == 0`.
    pub fn new(config: ComputeAgentConfig) -> Result<Self> {
        if config.host_id.is_empty() || config.publish_interval_ms == 0 || config.offer_ttl_secs == 0 {
            return Err(Failure::invalid_harness(
                "compute agent requires non-empty host_id and positive publish interval / TTL",
            ));
        }
        Ok(Self {
            config,
            ledger: ComputeReservationLedger::new(),
        })
    }

    /// Borrow the agent configuration.
    #[must_use]
    pub const fn config(&self) -> &ComputeAgentConfig {
        &self.config
    }

    /// Borrow the reservation ledger.
    #[must_use]
    pub const fn ledger(&self) -> &ComputeReservationLedger {
        &self.ledger
    }

    /// Mutably borrow the reservation ledger.
    pub fn ledger_mut(&mut self) -> &mut ComputeReservationLedger {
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
    pub fn metrics(&self) -> ComputeMetricsSnapshot {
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
    ) -> Result<ComputeOfferPublishOutcome>
    where
        F: FnOnce(u64) -> Result<molten_core::compute_capacity::Offer>,
    {
        let now_secs = now_ms / 1_000;
        let reaped = self.ledger.reap_expired(now_secs);
        if !reaped.is_empty() {
            sink.emit(
                &TelemetryEvent::new(now_ms, TelemetryLevel::Info, "compute-agent", "reservations_reaped")
                    .with_field("host_id", self.config.host_id.clone())
                    .with_field("count", reaped.len().to_string()),
            )
            .map_err(Failure::from)?;
        }

        if let Some(last_ms) = self.ledger.last_publish_ms() {
            let next_due_ms = last_ms.saturating_add(self.config.publish_interval_ms);
            if now_ms < next_due_ms {
                return Ok(ComputeOfferPublishOutcome::Skipped { next_due_ms });
            }
        }

        let offer = probe_offer(now_secs)?;
        if offer.host_id != self.config.host_id {
            return Err(Failure::invalid_harness(format!(
                "probed offer host_id {} does not match compute agent host_id {}",
                offer.host_id, self.config.host_id
            )));
        }
        let revision = offer.revision;
        let pools = offer.pools.len();
        let views = offer.views.len();
        self.ledger.record_offer(offer, now_ms)?;

        sink.emit(
            &TelemetryEvent::new(now_ms, TelemetryLevel::Info, "compute-agent", "offer_published")
                .with_field("host_id", self.config.host_id.clone())
                .with_field("revision", revision.to_string())
                .with_field("pools", pools.to_string())
                .with_field("views", views.to_string()),
        )
        .map_err(Failure::from)?;

        Ok(ComputeOfferPublishOutcome::Published { revision, pools, views })
    }
}
