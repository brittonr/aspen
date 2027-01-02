//! Monotonic Raft fence-token guard for coordination-delivery claims and completions.
//!
//! Ensures stale leaders or workers carrying superseded `(fence_term, fence_index, fence_sequence)`
//! tokens cannot mutate or complete fenced delivery queue claims.

mod fault;
#[cfg(test)]
mod tests;

pub use fault::FenceError;

/// Strictly monotonic Raft fencing coordinate for delivery queue ownership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FenceToken {
    pub term: u64,
    pub log_index: u64,
    pub sequence: u64,
}

impl FenceToken {
    pub const ZERO: Self = Self {
        term: 0,
        log_index: 0,
        sequence: 0,
    };
}

/// Active lease-bound delivery claim carrying its monotonic [`FenceToken`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencedClaim {
    pub queue_id: String,
    pub item_ref: String,
    pub consumer_id: String,
    pub fence: FenceToken,
    pub lease_until_tick: u64,
}

/// Deterministic per-item Raft fencing tracker for the coordination-delivery shell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FenceGuard {
    logical_tick: u64,
    high_water: std::collections::BTreeMap<(String, String), FenceToken>,
    active_claims: std::collections::BTreeMap<(String, String), FencedClaim>,
}

/// Queue/item key for querying [`FenceGuard`] state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FencedItemKey<'a> {
    pub queue_id: &'a str,
    pub item_ref: &'a str,
}

/// Parameters for admitting a fenced delivery claim via [`FenceGuard::claim`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimInput<'a> {
    pub queue_id: &'a str,
    pub item_ref: &'a str,
    pub consumer_id: &'a str,
    pub fence: FenceToken,
    pub lease_ticks: u64,
    pub now_tick: u64,
}

/// Parameters for completing a fenced delivery claim via [`FenceGuard::complete`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompleteClaimInput<'a> {
    pub queue_id: &'a str,
    pub item_ref: &'a str,
    pub consumer_id: &'a str,
    pub fence: FenceToken,
    pub now_tick: u64,
}

impl FenceGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn high_water_for(&self, key: FencedItemKey<'_>) -> Option<FenceToken> {
        self.high_water.get(&(key.queue_id.to_owned(), key.item_ref.to_owned())).copied()
    }

    pub fn active_claim(&self, key: FencedItemKey<'_>) -> Option<&FencedClaim> {
        self.active_claims.get(&(key.queue_id.to_owned(), key.item_ref.to_owned()))
    }

    /// Admit a fenced delivery claim; requires a strictly higher [`FenceToken`] than any
    /// previously observed fence for `(queue_id, item_ref)` and no unexpired conflicting holder.
    pub fn claim(&mut self, input: ClaimInput<'_>) -> Result<FencedClaim, FenceError> {
        let ClaimInput {
            queue_id,
            item_ref,
            consumer_id,
            fence,
            lease_ticks,
            now_tick,
        } = input;
        require_non_empty(NonEmptyField {
            value: queue_id,
            field: "queue_id",
        })?;
        require_non_empty(NonEmptyField {
            value: item_ref,
            field: "item_ref",
        })?;
        require_non_empty(NonEmptyField {
            value: consumer_id,
            field: "consumer_id",
        })?;
        if lease_ticks == 0 {
            return Err(FenceError::EmptyField("lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_until_tick = now_tick.checked_add(lease_ticks).ok_or(FenceError::EmptyField("lease_ticks"))?;

        if fence == FenceToken::ZERO {
            return Err(FenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: FenceToken::ZERO,
                presented: fence,
            });
        }
        let key = (queue_id.to_owned(), item_ref.to_owned());
        if let Some(&hwm) = self.high_water.get(&key)
            && fence <= hwm
        {
            return Err(FenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        if let Some(existing) = self.active_claims.get(&key)
            && existing.lease_until_tick > now_tick
        {
            return Err(FenceError::ClaimHeld {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                holder: existing.consumer_id.clone(),
                lease_until_tick: existing.lease_until_tick,
            });
        }

        self.logical_tick = now_tick;
        let claim = FencedClaim {
            queue_id: queue_id.to_owned(),
            item_ref: item_ref.to_owned(),
            consumer_id: consumer_id.to_owned(),
            fence,
            lease_until_tick,
        };
        self.high_water.insert(key.clone(), fence);
        self.active_claims.insert(key, claim.clone());
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert!(claim.lease_until_tick > now_tick);
        Ok(claim)
    }

    /// Complete a fenced delivery claim; rejects stale fences, expired leases, or wrong consumers.
    pub fn complete(&mut self, input: CompleteClaimInput<'_>) -> Result<FencedClaim, FenceError> {
        let CompleteClaimInput {
            queue_id,
            item_ref,
            consumer_id,
            fence,
            now_tick,
        } = input;
        self.check_tick_monotonic(now_tick)?;
        let key = (queue_id.to_owned(), item_ref.to_owned());
        if let Some(&hwm) = self.high_water.get(&key)
            && fence < hwm
        {
            return Err(FenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: hwm,
                presented: fence,
            });
        }
        let existing = self.active_claims.get(&key).ok_or_else(|| FenceError::ClaimNotFound {
            queue_id: queue_id.to_owned(),
            item_ref: item_ref.to_owned(),
        })?;
        if existing.fence != fence {
            return Err(FenceError::StaleFence {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                high_water: existing.fence,
                presented: fence,
            });
        }
        if existing.consumer_id != consumer_id {
            return Err(FenceError::ConsumerMismatch {
                expected: existing.consumer_id.clone(),
                presented: consumer_id.to_owned(),
            });
        }
        if now_tick >= existing.lease_until_tick {
            return Err(FenceError::LeaseExpired {
                queue_id: queue_id.to_owned(),
                item_ref: item_ref.to_owned(),
                lease_until_tick: existing.lease_until_tick,
                now_tick,
            });
        }
        self.logical_tick = now_tick;
        let completed = self.active_claims.remove(&key).ok_or_else(|| FenceError::ClaimNotFound {
            queue_id: queue_id.to_owned(),
            item_ref: item_ref.to_owned(),
        })?;
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert_eq!(completed.fence, fence);
        Ok(completed)
    }

    /// Expire all elapsed delivery claims at `now_tick` in deterministic sorted order.
    pub fn expire_claims(&mut self, now_tick: u64) -> Result<Vec<FencedClaim>, FenceError> {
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

    fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), FenceError> {
        if now_tick < self.logical_tick {
            return Err(FenceError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }
}

struct NonEmptyField<'a> {
    value: &'a str,
    field: &'static str,
}

fn require_non_empty(input: NonEmptyField<'_>) -> Result<(), FenceError> {
    if input.value.trim().is_empty() {
        return Err(FenceError::EmptyField(input.field));
    }
    Ok(())
}
