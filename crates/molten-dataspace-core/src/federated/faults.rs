//! Typed errors and token validation for [`super::FederatedDataspaceState`].

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Typed errors returned by [`super::FederatedDataspaceState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FederatedDataspaceError {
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
}

impl core::fmt::Display for FederatedDataspaceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidIdentifier { label, detail } => write!(formatter, "invalid {label}: {detail}"),
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical tick {presented_tick} regressed below {current_tick}"),
            Self::LeaseAlreadyExpired {
                now_tick,
                lease_expires_tick,
            } => write!(formatter, "assertion lease already expired at tick {lease_expires_tick} (now={now_tick})"),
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
            Self::AssertionNotFound(key) => {
                write!(
                    formatter,
                    "federated assertion ({}, {}, {}) not found",
                    key.origin_node, key.facet_id, key.value_ref
                )
            }
            Self::CapacityExceeded(label) => write!(formatter, "federated dataspace capacity exceeded for {label}"),
        }
    }
}

impl core::error::Error for FederatedDataspaceError {}

pub(super) fn check_token(label: &'static str, value: &str) -> Result<(), FederatedDataspaceError> {
    crate::dataspace::facets::validate_facet_token(label, value).map_err(|err| {
        FederatedDataspaceError::InvalidIdentifier {
            label,
            detail: format!("{err}"),
        }
    })
}
