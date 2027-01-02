//! Typed errors and token validation for [`super::FederatedState`].

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Typed errors returned by [`super::FederatedState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FederatedError {
    InvalidIdentifier {
        label: &'static str,
        detail: String,
    },
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    LeaseAlreadyExpired {
        now_tick: u64,
        lease_expires_tick: u64,
    },
    StaleLeaseEpoch {
        origin_node: String,
        min_epoch: u64,
        presented_epoch: u64,
    },
    RevokedByTombstone {
        subject: RevocationSubject,
        tombstone_epoch: u64,
        presented_epoch: u64,
    },
    StaleRevocationEpoch {
        subject: RevocationSubject,
        current_epoch: u64,
        presented_epoch: u64,
    },
    AssertionNotFound(FederatedAssertionKey),
    CapacityExceeded(&'static str),
    InvalidInterestPattern {
        detail: String,
    },
    PatternExceededBounds {
        actual_bytes: usize,
        max_bytes: usize,
    },
    UnauthorizedOperation {
        peer_node: String,
        action: &'static str,
        detail: String,
    },
    InvalidAntiEntropySignature {
        origin_node: String,
        signer_key_id: String,
    },
    ReconcileDepthExceeded {
        max_depth: usize,
    },
    InvalidSessionHandoff {
        origin_node: String,
        facet_id: String,
        current_generation: u64,
        presented_generation: u64,
    },
}

impl FederatedError {
    fn fmt_policy_or_sync(&self, formatter: &mut core::fmt::Formatter<'_>) -> Option<core::fmt::Result> {
        Some(match self {
            Self::AssertionNotFound(key) => write!(
                formatter,
                "federated assertion ({}, {}, {}) not found",
                key.origin_node, key.facet_id, key.value_ref
            ),
            Self::CapacityExceeded(label) => write!(formatter, "federated dataspace capacity exceeded for {label}"),
            Self::InvalidInterestPattern { detail } => {
                write!(formatter, "invalid federated interest pattern: {detail}")
            }
            Self::PatternExceededBounds {
                actual_bytes,
                max_bytes,
            } => {
                write!(formatter, "federated interest pattern size {actual_bytes} exceeds limit {max_bytes}")
            }
            Self::UnauthorizedOperation {
                peer_node,
                action,
                detail,
            } => {
                write!(formatter, "unauthorized federated {action} for peer `{peer_node}`: {detail}")
            }
            Self::InvalidAntiEntropySignature {
                origin_node,
                signer_key_id,
            } => write!(
                formatter,
                "invalid anti-entropy digest signature for `{origin_node}` from signer `{signer_key_id}`"
            ),
            Self::ReconcileDepthExceeded { max_depth } => {
                write!(formatter, "range reconciliation depth exceeded maximum {max_depth}")
            }
            Self::InvalidSessionHandoff {
                origin_node,
                facet_id,
                current_generation,
                presented_generation,
            } => write!(
                formatter,
                "invalid session handoff for ({origin_node}, {facet_id}): generation {presented_generation} is not strictly newer than {current_generation}"
            ),
            _ => return None,
        })
    }
}

impl core::fmt::Display for FederatedError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if let Some(result) = self.fmt_policy_or_sync(formatter) {
            return result;
        }
        debug_assert!(!matches!(self, Self::AssertionNotFound(_) | Self::CapacityExceeded(_)));
        debug_assert!(!matches!(self, Self::ReconcileDepthExceeded { .. }));
        match self {
            Self::InvalidIdentifier { label, detail } => write!(formatter, "invalid {label}: {detail}"),
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => {
                write!(formatter, "logical tick {presented_tick} regressed below {current_tick}")
            }
            Self::LeaseAlreadyExpired {
                now_tick,
                lease_expires_tick,
            } => {
                write!(formatter, "assertion lease already expired at tick {lease_expires_tick} (now={now_tick})")
            }
            Self::StaleLeaseEpoch {
                origin_node,
                min_epoch,
                presented_epoch,
            } => write!(
                formatter,
                "stale lease_epoch {presented_epoch} for peer `{origin_node}` (minimum admitted epoch is {min_epoch})"
            ),
            Self::RevokedByTombstone {
                subject,
                tombstone_epoch,
                presented_epoch,
            } => write!(
                formatter,
                "assertion blocked by revocation tombstone {subject:?} at epoch {tombstone_epoch} (presented epoch {presented_epoch})"
            ),
            Self::StaleRevocationEpoch {
                subject,
                current_epoch,
                presented_epoch,
            } => write!(
                formatter,
                "stale revocation_epoch {presented_epoch} for {subject:?} (current monotonic epoch is {current_epoch})"
            ),
            _ => Ok(()),
        }
    }
}

impl core::error::Error for FederatedError {}

pub(super) fn check_token(
    label: molten_preserves_core::view::FieldLabel<'static>,
    value: &str,
) -> Result<(), FederatedError> {
    crate::dataspace::facets::validate_facet_token(label, value).map_err(|err| FederatedError::InvalidIdentifier {
        label: label.as_str(),
        detail: format!("{err}"),
    })
}
