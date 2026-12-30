//! Monotonic Raft fence-token guard for coordination-delivery claims and completions.
//!
//! Ensures stale leaders or workers carrying superseded `(fence_term, fence_index, fence_sequence)`
//! tokens cannot mutate or complete fenced delivery queue claims.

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

/// Refusal reasons emitted by [`DeliveryFenceGuard`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliveryFenceError {
    EmptyField(&'static str),
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    StaleFence {
        queue_id: String,
        item_ref: String,
        high_water: DeliveryFenceToken,
        presented: DeliveryFenceToken,
    },
    ClaimHeld {
        queue_id: String,
        item_ref: String,
        holder: String,
        lease_until_tick: u64,
    },
    ClaimNotFound {
        queue_id: String,
        item_ref: String,
    },
    LeaseExpired {
        queue_id: String,
        item_ref: String,
        lease_until_tick: u64,
        now_tick: u64,
    },
    ConsumerMismatch {
        expected: String,
        presented: String,
    },
}

impl std::fmt::Display for DeliveryFenceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(formatter, "delivery fence field `{field}` must not be empty"),
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical tick {presented_tick} regressed below {current_tick}"),
            Self::StaleFence {
                queue_id,
                item_ref,
                high_water,
                presented,
            } => write!(
                formatter,
                "stale delivery fence for `{queue_id}/{item_ref}`: presented {presented:?}, high-water {high_water:?}"
            ),
            Self::ClaimHeld {
                queue_id,
                item_ref,
                holder,
                lease_until_tick,
            } => write!(
                formatter,
                "delivery item `{queue_id}/{item_ref}` is held by `{holder}` until tick {lease_until_tick}"
            ),
            Self::ClaimNotFound { queue_id, item_ref } => {
                write!(formatter, "no active delivery claim for `{queue_id}/{item_ref}`")
            }
            Self::LeaseExpired {
                queue_id,
                item_ref,
                lease_until_tick,
                now_tick,
            } => write!(
                formatter,
                "delivery claim `{queue_id}/{item_ref}` expired at tick {lease_until_tick} (now={now_tick})"
            ),
            Self::ConsumerMismatch { expected, presented } => {
                write!(formatter, "delivery consumer mismatch: expected `{expected}`, got `{presented}`")
            }
        }
    }
}

impl std::error::Error for DeliveryFenceError {}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivery_fence_guard_blocks_stale_workers_after_lease_takeover() {
        let mut guard = DeliveryFenceGuard::new();
        let fence1 = DeliveryFenceToken {
            term: 1,
            log_index: 5,
            sequence: 1,
        };
        let fence2 = DeliveryFenceToken {
            term: 2,
            log_index: 9,
            sequence: 2,
        };

        let c1 = guard
            .claim(DeliveryClaimInput {
                queue_id: "jobs-q",
                item_ref: "item-1",
                consumer_id: "worker-a",
                fence: fence1,
                lease_ticks: 20,
                now_tick: 100,
            })
            .expect("worker-a claims item-1");
        assert_eq!(c1.lease_until_tick, 120);

        // Concurrent claim before expiry is denied even with a higher fence.
        assert!(matches!(
            guard.claim(DeliveryClaimInput {
                queue_id: "jobs-q",
                item_ref: "item-1",
                consumer_id: "worker-b",
                fence: fence2,
                lease_ticks: 20,
                now_tick: 110,
            }),
            Err(DeliveryFenceError::ClaimHeld { .. })
        ));

        // After expiry at tick 120, worker-b takes over with strictly higher fence2.
        let expired = guard.expire_claims(120).expect("expire claims");
        assert_eq!(expired.len(), 1);
        guard
            .claim(DeliveryClaimInput {
                queue_id: "jobs-q",
                item_ref: "item-1",
                consumer_id: "worker-b",
                fence: fence2,
                lease_ticks: 30,
                now_tick: 125,
            })
            .expect("worker-b takes over");

        // Stale worker-a trying to complete with fence1 MUST be rejected.
        assert_eq!(
            guard.complete("jobs-q", "item-1", "worker-a", fence1, 130),
            Err(DeliveryFenceError::StaleFence {
                queue_id: "jobs-q".into(),
                item_ref: "item-1".into(),
                high_water: fence2,
                presented: fence1,
            })
        );

        // Current worker-b completes cleanly with fence2.
        let done = guard.complete("jobs-q", "item-1", "worker-b", fence2, 135).expect("worker-b completes");
        assert_eq!(done.consumer_id, "worker-b");
        assert!(guard.active_claim("jobs-q", "item-1").is_none());

        // ZERO fence token on first claim, lease overflow, and rejected calls with u64::MAX must
        // fail closed without poisoning logical_tick.
        assert!(matches!(
            guard.claim(DeliveryClaimInput {
                queue_id: "jobs-q",
                item_ref: "item-2",
                consumer_id: "worker-c",
                fence: DeliveryFenceToken::ZERO,
                lease_ticks: 10,
                now_tick: 140,
            }),
            Err(DeliveryFenceError::StaleFence { .. })
        ));
        assert!(matches!(
            guard.claim(DeliveryClaimInput {
                queue_id: "jobs-q",
                item_ref: "item-2",
                consumer_id: "worker-c",
                fence: fence1,
                lease_ticks: 10,
                now_tick: u64::MAX,
            }),
            Err(DeliveryFenceError::EmptyField("lease_ticks"))
        ));
        assert!(matches!(
            guard.complete("jobs-q", "item-2", "worker-c", fence1, u64::MAX),
            Err(DeliveryFenceError::ClaimNotFound { .. })
        ));
        assert_eq!(guard.logical_tick(), 135);
    }
}
