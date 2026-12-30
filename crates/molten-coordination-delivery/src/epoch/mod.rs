//! Monotonic Raft fence-token guard for coordination-delivery claims and completions.
//!
//! Ensures stale leaders or workers carrying superseded `(fence_term, fence_index, fence_sequence)`
//! tokens cannot mutate or complete fenced delivery queue claims.

mod fault;
#[cfg(test)]
mod tests;

pub use fault::DeliveryFenceError;

/// Strictly monotonic Raft fencing coordinate for delivery queue ownership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeliveryFenceToken {
    pub term: u64,
    pub log_index: u64,
    pub sequence: u64,
}

impl DeliveryFenceToken {
    pub const ZERO: Self = Self {
        term: 0,
        log_index: 0,
        sequence: 0,
    };
}

/// Active lease-bound delivery claim carrying its monotonic [`DeliveryFenceToken`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencedDeliveryClaim {
    pub queue_id: String,
    pub item_ref: String,
    pub consumer_id: String,
    pub fence: DeliveryFenceToken,
    pub lease_until_tick: u64,
}

/// Deterministic per-item Raft fencing tracker for the coordination-delivery shell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliveryFenceGuard {
    logical_tick: u64,
    high_water: std::collections::BTreeMap<(String, String), DeliveryFenceToken>,
    active_claims: std::collections::BTreeMap<(String, String), FencedDeliveryClaim>,
}

/// Parameters for admitting a fenced delivery claim via [`DeliveryFenceGuard::claim`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryClaimInput<'a> {
    pub queue_id: &'a str,
    pub item_ref: &'a str,
    pub consumer_id: &'a str,
    pub fence: DeliveryFenceToken,
    pub lease_ticks: u64,
    pub now_tick: u64,
}

impl DeliveryFenceGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn high_water_for(&self, queue_id: &str, item_ref: &str) -> Option<DeliveryFenceToken> {
        self.high_water.get(&(queue_id.to_owned(), item_ref.to_owned())).copied()
    }

    pub fn active_claim(&self, queue_id: &str, item_ref: &str) -> Option<&FencedDeliveryClaim> {
        self.active_claims.get(&(queue_id.to_owned(), item_ref.to_owned()))
    }

    /// Admit a fenced delivery claim; requires a strictly higher [`DeliveryFenceToken`] than any
    /// previously observed fence for `(queue_id, item_ref)` and no unexpired conflicting holder.
    pub fn claim(&mut self, input: DeliveryClaimInput<'_>) -> Result<FencedDeliveryClaim, DeliveryFenceError> {
        let DeliveryClaimInput {
            queue_id,
            item_ref,
            consumer_id,
            fence,
            lease_ticks,
            now_tick,
        } = input;
        require_non_empty(queue_id, "queue_id")?;
        require_non_empty(item_ref, "item_ref")?;
        require_non_empty(consumer_id, "consumer_id")?;
        if lease_ticks == 0 {
            return Err(DeliveryFenceError::EmptyField("lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_until_tick =
            now_tick.checked_add(lease_ticks).ok_or(DeliveryFenceError::EmptyField("lease_ticks"))?;

        if fence == DeliveryFenceToken::ZERO {
            return Err(DeliveryFenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: DeliveryFenceToken::ZERO,
                presented: fence,
            });
        }
        let key = (queue_id.to_owned(), item_ref.to_owned());
        if let Some(&hwm) = self.high_water.get(&key)
            && fence <= hwm
        {
            return Err(DeliveryFenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        if let Some(existing) = self.active_claims.get(&key)
            && existing.lease_until_tick > now_tick
        {
            return Err(DeliveryFenceError::ClaimHeld {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                holder: existing.consumer_id.clone(),
                lease_until_tick: existing.lease_until_tick,
            });
        }

        self.logical_tick = now_tick;
        let claim = FencedDeliveryClaim {
            queue_id: queue_id.to_owned(),
            item_ref: item_ref.to_owned(),
            consumer_id: consumer_id.to_owned(),
            fence,
            lease_until_tick,
        };
        self.high_water.insert(key.clone(), fence);
        self.active_claims.insert(key, claim.clone());
        Ok(claim)
    }

    /// Complete a fenced delivery claim; rejects stale fences, expired leases, or wrong consumers.
    pub fn complete(
        &mut self,
        queue_id: &str,
        item_ref: &str,
        consumer_id: &str,
        fence: DeliveryFenceToken,
        now_tick: u64,
    ) -> Result<FencedDeliveryClaim, DeliveryFenceError> {
        self.check_tick_monotonic(now_tick)?;
        let key = (queue_id.to_owned(), item_ref.to_owned());
        if let Some(&hwm) = self.high_water.get(&key)
            && fence < hwm
        {
            return Err(DeliveryFenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        let existing = self.active_claims.get(&key).ok_or_else(|| DeliveryFenceError::ClaimNotFound {
            queue_id: queue_id.to_owned(),
            item_ref: item_ref.to_owned(),
        })?;
        if existing.fence != fence {
            return Err(DeliveryFenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: existing.fence,
                presented: fence,
            });
        }
        if existing.consumer_id != consumer_id {
            return Err(DeliveryFenceError::ConsumerMismatch {
                expected: existing.consumer_id.clone(),
                presented: consumer_id.to_owned(),
            });
        }
        if now_tick >= existing.lease_until_tick {
            return Err(DeliveryFenceError::LeaseExpired {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                lease_until_tick: existing.lease_until_tick,
                now_tick,
            });
        }
        self.logical_tick = now_tick;
        self.active_claims.remove(&key).ok_or_else(|| DeliveryFenceError::ClaimNotFound {
            queue_id: queue_id.to_owned(),
            item_ref: item_ref.to_owned(),
        })
    }

    /// Expire all elapsed delivery claims at `now_tick` in deterministic sorted order.
    pub fn expire_claims(&mut self, now_tick: u64) -> Result<Vec<FencedDeliveryClaim>, DeliveryFenceError> {
        self.check_tick_monotonic(now_tick)?;
        self.logical_tick = now_tick;
        let expired_keys: Vec<(String, String)> = self
            .active_claims
            .iter()
            .filter(|(_, claim)| claim.lease_until_tick <= now_tick)
            .map(|(key, _)| key.clone())
            .collect();
        let mut expired = Vec::with_capacity(expired_keys.len());
        for key in expired_keys {
            if let Some(claim) = self.active_claims.remove(&key) {
                expired.push(claim);
            }
        }
        Ok(expired)
    }

    fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), DeliveryFenceError> {
        if now_tick < self.logical_tick {
            return Err(DeliveryFenceError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }
}

fn require_non_empty(value: &str, field: &'static str) -> Result<(), DeliveryFenceError> {
    if value.trim().is_empty() {
        return Err(DeliveryFenceError::EmptyField(field));
    }
    Ok(())
}
