//! Deterministic receive budgeting before identity-reference resolution.
//!
//! A shell supplies an observed network address and completed-handshake facts.
//! Passing this gate is not membership, trust, or capability admission.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Observed IPv4 address or IPv6 /64, never a claimed peer identity or port.
/// IPv4-mapped IPv6 addresses share the corresponding IPv4 bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReceiveSource(SourceKey);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SourceKey {
    Ipv4(core::net::Ipv4Addr),
    Ipv6Prefix([u8; 8]),
}

impl From<core::net::IpAddr> for ReceiveSource {
    fn from(address: core::net::IpAddr) -> Self {
        match address {
            core::net::IpAddr::V4(address) => Self::from(address),
            core::net::IpAddr::V6(address) => Self::from(address),
        }
    }
}

impl From<core::net::Ipv4Addr> for ReceiveSource {
    fn from(address: core::net::Ipv4Addr) -> Self {
        Self(SourceKey::Ipv4(address))
    }
}

impl From<core::net::Ipv6Addr> for ReceiveSource {
    fn from(address: core::net::Ipv6Addr) -> Self {
        if let Some(address) = address.to_ipv4_mapped() {
            return Self::from(address);
        }
        let octets = address.octets();
        Self(SourceKey::Ipv6Prefix([
            octets[0], octets[1], octets[2], octets[3], octets[4], octets[5], octets[6], octets[7],
        ]))
    }
}

/// One token per attempt; one token refills per interval, up to `burst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceiveBudget {
    pub burst: u64,
    pub refill_ticks: u64,
    pub max_sources: usize,
}

/// Bounded handshake facts only; no reference resolution takes place here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiveObservation {
    pub peer_identity: String,
    pub peer_context_ref: String,
    pub service_id: String,
    pub alpn: String,
    pub generation: u64,
    pub role: EndpointParticipantRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReceiveObservationField {
    PeerIdentity,
    PeerContextRef,
    ServiceId,
    Alpn,
    Generation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReceiveDenyReason {
    InvalidBudget,
    BudgetOverflow,
    SourceSaturated,
    BackwardsTime,
    TickOverflow,
    RateLimited,
    InvalidObservation(ReceiveObservationField),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceiveDeny {
    pub reason: ReceiveDenyReason,
    /// Relative injected ticks; None means retrying after a delay is not sufficient.
    pub retry_ticks: Option<u64>,
}

impl ReceiveDeny {
    pub const fn code(self) -> &'static str {
        match self.reason {
            ReceiveDenyReason::InvalidBudget => "receive-invalid-budget",
            ReceiveDenyReason::BudgetOverflow => "receive-budget-overflow",
            ReceiveDenyReason::SourceSaturated => "receive-source-saturated",
            ReceiveDenyReason::BackwardsTime => "receive-backwards-time",
            ReceiveDenyReason::TickOverflow => "receive-tick-overflow",
            ReceiveDenyReason::RateLimited => "receive-rate-limited",
            ReceiveDenyReason::InvalidObservation(_) => "receive-invalid-observation",
        }
    }

    const fn terminal(reason: ReceiveDenyReason) -> Self {
        Self {
            reason,
            retry_ticks: None,
        }
    }
}

/// Proof that this observation consumed a receive-budget token.
///
/// Construction is private, including from other modules in molten-core.
/// `GatedInbound` is deliberately not Clone: handlers consume the gate result.
///
/// ```compile_fail
/// use molten_core::fabric_transport::{GatedInbound, ReceiveObservation};
/// fn forge(observation: ReceiveObservation) -> GatedInbound {
///     GatedInbound { observation }
/// }
/// ```
///
/// A costly handler requiring the proof cannot receive raw observations.
///
/// ```compile_fail
/// use molten_core::fabric_transport::{GatedInbound, ReceiveObservation};
/// fn costly_authority_handler(_inbound: GatedInbound) {}
/// fn bypass(observation: ReceiveObservation) {
///     costly_authority_handler(observation);
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct GatedInbound {
    observation: ReceiveObservation,
}

impl GatedInbound {
    pub fn observation(&self) -> &ReceiveObservation {
        &self.observation
    }
}

#[derive(Debug)]
struct ReceiveBucket {
    tokens: u64,
    refill_at: u64,
}

/// Bounded source registry with no eviction or identity-churn reset path.
///
/// Keep one gate alive for the listener lifetime. Reconstructing a gate resets
/// its budget and is an explicit owner lifecycle decision, not a denial retry.
#[derive(Debug)]
pub struct ReceiveGate {
    budget: ReceiveBudget,
    /// `budget.refill_ticks`, proven non-zero when the gate was built.
    refill_interval: core::num::NonZeroU64,
    buckets: alloc::collections::BTreeMap<ReceiveSource, ReceiveBucket>,
    last_observed_tick: Option<u64>,
}

// r[impl molten.fabric_transport.receive_gate]
impl ReceiveGate {
    pub fn new(budget: ReceiveBudget) -> Result<Self, ReceiveDeny> {
        let Some(refill_interval) = core::num::NonZeroU64::new(budget.refill_ticks) else {
            return Err(ReceiveDeny::terminal(ReceiveDenyReason::InvalidBudget));
        };
        if budget.burst == 0 || budget.max_sources == 0 {
            return Err(ReceiveDeny::terminal(ReceiveDenyReason::InvalidBudget));
        }
        if budget.burst.checked_mul(budget.refill_ticks).is_none() {
            return Err(ReceiveDeny::terminal(ReceiveDenyReason::BudgetOverflow));
        }
        Ok(Self {
            budget,
            refill_interval,
            buckets: alloc::collections::BTreeMap::new(),
            last_observed_tick: None,
        })
    }

    /// Charge the source before validating bounded facts or resolving any refs.
    ///
    /// Equal ticks are permitted. Backwards time is rejected globally, even for
    /// unseen sources. Monotonic denied attempts advance the high-water mark.
    /// Malformed observations consume tokens, so invalid input is not a bypass.
    pub fn admit_inbound(
        &mut self,
        source: ReceiveSource,
        observation: ReceiveObservation,
        now: u64,
    ) -> Result<GatedInbound, ReceiveDeny> {
        if self.last_observed_tick.is_some_and(|last| now < last) {
            return Err(ReceiveDeny::terminal(ReceiveDenyReason::BackwardsTime));
        }
        self.last_observed_tick = Some(now);
        let has_reached_source_capacity = self.buckets.len() >= self.budget.max_sources;
        let bucket = match self.buckets.entry(source) {
            alloc::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            alloc::collections::btree_map::Entry::Vacant(entry) => {
                if has_reached_source_capacity {
                    return Err(ReceiveDeny::terminal(ReceiveDenyReason::SourceSaturated));
                }
                entry.insert(ReceiveBucket {
                    tokens: self.budget.burst,
                    refill_at: now,
                })
            }
        };
        let elapsed = now.saturating_sub(bucket.refill_at);
        let refill = elapsed / self.refill_interval;
        let missing = self.budget.burst.saturating_sub(bucket.tokens);
        if refill >= missing {
            bucket.tokens = self.budget.burst;
            bucket.refill_at = now;
        } else {
            // refill < missing guarantees this addition cannot exceed burst.
            bucket.tokens = bucket.tokens.saturating_add(refill);
            bucket.refill_at = now.saturating_sub(elapsed % self.refill_interval);
        }
        if bucket.tokens == 0 {
            let retry_ticks = self.budget.refill_ticks.saturating_sub(now.saturating_sub(bucket.refill_at));
            if now.checked_add(retry_ticks).is_none() {
                return Err(ReceiveDeny::terminal(ReceiveDenyReason::TickOverflow));
            }
            return Err(ReceiveDeny {
                reason: ReceiveDenyReason::RateLimited,
                retry_ticks: Some(retry_ticks),
            });
        }
        bucket.tokens = bucket.tokens.saturating_sub(1);
        validate_observation(&observation)?;
        debug_assert!(self.buckets.len() <= self.budget.max_sources);
        debug_assert_eq!(self.last_observed_tick, Some(now));
        Ok(GatedInbound { observation })
    }
}

fn validate_observation(observation: &ReceiveObservation) -> Result<(), ReceiveDeny> {
    match invalid_observation_field(observation) {
        Some(field) => Err(ReceiveDeny::terminal(ReceiveDenyReason::InvalidObservation(field))),
        None => Ok(()),
    }
}

/// The first malformed field in declaration order, if any.
fn invalid_observation_field(observation: &ReceiveObservation) -> Option<ReceiveObservationField> {
    if !is_bounded_graphic(&observation.peer_identity) {
        return Some(ReceiveObservationField::PeerIdentity);
    }
    if !crate::fabric::valid_blake3_ref(&observation.peer_context_ref) {
        return Some(ReceiveObservationField::PeerContextRef);
    }
    if observation.service_id.len() > MAX_TRANSPORT_TEXT_BYTES
        || !crate::fabric::valid_fabric_token(&observation.service_id)
    {
        return Some(ReceiveObservationField::ServiceId);
    }
    if !is_bounded_graphic(&observation.alpn) {
        return Some(ReceiveObservationField::Alpn);
    }
    if observation.generation == 0 {
        return Some(ReceiveObservationField::Generation);
    }
    debug_assert!(crate::fabric::valid_blake3_ref(&observation.peer_context_ref));
    debug_assert!(observation.generation > 0);
    None
}

fn is_bounded_graphic(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_TRANSPORT_TEXT_BYTES && value.bytes().all(|byte| byte.is_ascii_graphic())
}

// r[verify molten.fabric_transport.receive_gate]
#[cfg(test)]
mod tests;
