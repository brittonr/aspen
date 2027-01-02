//! Bounded Preserves record-pattern interest-filter validation and capability-scoped admission
//! (`#![no_std]` + `alloc`).
//!
//! Enforces existing record-pattern depth/position ceilings alongside byte and per-peer quota
//! limits so remote peers cannot register unbounded patterns or access namespaces outside their
//! UCAN/Basalt grant.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::faults::*;
use super::model::*;
use crate::datum::*;
use crate::predicates::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Maximum canonical packed byte length of a federated interest pattern.
pub const MAX_INTEREST_PATTERN_BYTES: usize = 4_096;
/// Maximum concurrent subscriptions admitted for any single peer node.
pub const MAX_SUBSCRIPTIONS_PER_PEER: usize = 64;
/// Maximum concurrent assertions admitted for any single peer node.
pub const MAX_ASSERTIONS_PER_PEER: usize = 512;

/// Configurable interest-filter and quota ceilings (clamped to crate hard ceilings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FederatedInterestPolicy {
    pub max_pattern_bytes: usize,
    pub max_subscriptions_per_peer: usize,
    pub max_assertions_per_peer: usize,
}

impl Default for FederatedInterestPolicy {
    fn default() -> Self {
        Self {
            max_pattern_bytes: MAX_INTEREST_PATTERN_BYTES,
            max_subscriptions_per_peer: MAX_SUBSCRIPTIONS_PER_PEER,
            max_assertions_per_peer: MAX_ASSERTIONS_PER_PEER,
        }
    }
}

impl FederatedInterestPolicy {
    /// Clamps every limit to the crate's compile-time upper bounds.
    pub const fn clamped(self) -> Self {
        let max_pattern_bytes = if self.max_pattern_bytes == 0 || self.max_pattern_bytes > MAX_INTEREST_PATTERN_BYTES {
            MAX_INTEREST_PATTERN_BYTES
        } else {
            self.max_pattern_bytes
        };
        let max_subscriptions_per_peer =
            if self.max_subscriptions_per_peer == 0 || self.max_subscriptions_per_peer > MAX_SUBSCRIPTIONS_PER_PEER {
                MAX_SUBSCRIPTIONS_PER_PEER
            } else {
                self.max_subscriptions_per_peer
            };
        let max_assertions_per_peer =
            if self.max_assertions_per_peer == 0 || self.max_assertions_per_peer > MAX_ASSERTIONS_PER_PEER {
                MAX_ASSERTIONS_PER_PEER
            } else {
                self.max_assertions_per_peer
            };
        Self {
            max_pattern_bytes,
            max_subscriptions_per_peer,
            max_assertions_per_peer,
        }
    }
}

/// Pure capability-scoped namespace grant authorizing a peer's federated dataspace actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FederatedNamespaceGrant {
    pub peer_node: String,
    pub capability_id: String,
    pub grant_generation: u64,
    pub expires_tick: u64,
    pub allowed_record_labels: alloc::collections::BTreeSet<String>,
    pub can_assert: bool,
    pub can_observe: bool,
    pub allow_wildcard_observe: bool,
}

/// Monotonic generation and expiry tick window for a [`FederatedNamespaceGrant`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantValidity {
    pub grant_generation: u64,
    pub expires_tick: u64,
}

impl FederatedNamespaceGrant {
    /// Builds a namespace-scoped grant admitting both `Assert` and `Observe` for `labels`.
    pub fn scoped(
        peer_node: impl Into<String>,
        capability_id: impl Into<String>,
        validity: GrantValidity,
        labels: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            peer_node: peer_node.into(),
            capability_id: capability_id.into(),
            grant_generation: validity.grant_generation,
            expires_tick: validity.expires_tick,
            allowed_record_labels: labels.into_iter().collect(),
            can_assert: true,
            can_observe: true,
            allow_wildcard_observe: false,
        }
    }

    pub fn is_expired_at(&self, now_tick: u64) -> bool {
        self.expires_tick <= now_tick
    }
}

pub(crate) const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}

/// Validates a federated Preserves observe interest pattern against canonical size, AST validity,
/// record depth (`<= 4`), declared position count (`<= 16`), and monotonic position order.
pub fn validate_interest_pattern(
    pattern_value: &RuntimeValue,
    max_pattern_bytes: u64,
) -> Result<RuntimePattern, FederatedError> {
    let actual_bytes = pattern_value.canonical_bytes().len();
    let effective_limit_bytes = match usize::try_from(max_pattern_bytes) {
        Ok(limit_bytes) => limit_bytes.min(MAX_INTEREST_PATTERN_BYTES),
        Err(_) => MAX_INTEREST_PATTERN_BYTES,
    };
    if actual_bytes > effective_limit_bytes {
        return Err(FederatedError::PatternExceededBounds {
            actual_bytes,
            max_bytes: effective_limit_bytes,
        });
    }
    let parsed =
        RuntimePattern::from_observe_value(pattern_value).map_err(|err| FederatedError::InvalidInterestPattern {
            detail: format!("{err}"),
        })?;
    parsed.validate().map_err(|err| FederatedError::InvalidInterestPattern {
        detail: format!("{err}"),
    })?;
    Ok(parsed)
}

/// Extracts the top-level symbol record label of a [`RuntimeValue`], if it is a symbol-labelled
/// Preserves record.
pub fn value_record_label(value: &RuntimeValue) -> Option<&str> {
    type Packed = molten_preserves_core::model::PackedValue;
    match value.as_packed() {
        Packed::Record(record) => record.label.as_symbol(),
        Packed::Boolean(_)
        | Packed::Double(_)
        | Packed::SignedInteger(_)
        | Packed::String(_)
        | Packed::ByteString(_)
        | Packed::Symbol(_)
        | Packed::Sequence(_)
        | Packed::Set(_)
        | Packed::Dictionary(_)
        | Packed::Embedded(_) => None,
    }
}

/// Validates whether `grant` authorizes `assertion` at `now_tick` before any state mutation.
pub fn admit_assertion_against_grant(
    grant: &FederatedNamespaceGrant,
    assertion: &FederatedAssertion,
    now_tick: u64,
) -> Result<(), FederatedError> {
    if grant.peer_node != assertion.origin_node {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: assertion.origin_node.clone(),
            action: "assert",
            detail: format!("grant belongs to peer `{}`", grant.peer_node),
        });
    }
    if !grant.can_assert {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: assertion.origin_node.clone(),
            action: "assert",
            detail: "grant does not permit Assert".into(),
        });
    }
    if grant.is_expired_at(now_tick) {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: assertion.origin_node.clone(),
            action: "assert",
            detail: format!("grant expired at tick {} (now={now_tick})", grant.expires_tick),
        });
    }
    if let Some(cap) = assertion.capability_id.as_deref()
        && cap != grant.capability_id
    {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: assertion.origin_node.clone(),
            action: "assert",
            detail: format!("capability_id `{cap}` does not match grant `{}`", grant.capability_id),
        });
    }
    let Some(label) = value_record_label(&assertion.value) else {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: assertion.origin_node.clone(),
            action: "assert",
            detail: "assertion value must be a symbol-labelled Preserves record".into(),
        });
    };
    if !grant.allowed_record_labels.contains(label) {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: assertion.origin_node.clone(),
            action: "assert",
            detail: format!("record namespace `{label}` is outside grant scope"),
        });
    }
    Ok(())
}

/// Validates whether `grant` authorizes `observer` (and its validated pattern) at `now_tick`.
pub fn admit_observer_against_grant(
    grant: &FederatedNamespaceGrant,
    observer: &FederatedObserver,
    pattern: &RuntimePattern,
    now_tick: u64,
) -> Result<(), FederatedError> {
    if grant.peer_node != observer.observer_node {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: observer.observer_node.clone(),
            action: "observe",
            detail: format!("grant belongs to peer `{}`", grant.peer_node),
        });
    }
    if !grant.can_observe {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: observer.observer_node.clone(),
            action: "observe",
            detail: "grant does not permit Observe".into(),
        });
    }
    if grant.is_expired_at(now_tick) {
        return Err(FederatedError::UnauthorizedOperation {
            peer_node: observer.observer_node.clone(),
            action: "observe",
            detail: format!("grant expired at tick {} (now={now_tick})", grant.expires_tick),
        });
    }
    match pattern {
        RuntimePattern::Record { label, .. } => {
            if !grant.allowed_record_labels.contains(label) {
                return Err(FederatedError::UnauthorizedOperation {
                    peer_node: observer.observer_node.clone(),
                    action: "observe",
                    detail: format!("record pattern namespace `{label}` is outside grant scope"),
                });
            }
            Ok(())
        }
        RuntimePattern::Exact(value) => {
            let Some(label) = value_record_label(value) else {
                return Err(FederatedError::UnauthorizedOperation {
                    peer_node: observer.observer_node.clone(),
                    action: "observe",
                    detail: "exact observe pattern must be a symbol-labelled Preserves record".into(),
                });
            };
            if !grant.allowed_record_labels.contains(label) {
                return Err(FederatedError::UnauthorizedOperation {
                    peer_node: observer.observer_node.clone(),
                    action: "observe",
                    detail: format!("exact pattern namespace `{label}` is outside grant scope"),
                });
            }
            Ok(())
        }
        RuntimePattern::Wildcard { .. } => {
            if !grant.allow_wildcard_observe {
                return Err(FederatedError::UnauthorizedOperation {
                    peer_node: observer.observer_node.clone(),
                    action: "observe",
                    detail: "wildcard observe is denied for namespace-scoped grant".into(),
                });
            }
            Ok(())
        }
    }
}
