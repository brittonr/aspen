//! Fail-closed error types and directive validation for [`super::ObservePriorityRevocationLane`].

/// Typed fail-closed errors returned by [`super::ObservePriorityRevocationLane`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PriorityRevocationLaneError {
    EmptyField(&'static str),
    InvalidAuthoritySignatureRef,
    InvalidRevocationEpoch,
    InvalidLeaseExpiryHorizon,
    RevocationDenylistCapacityExhausted,
    CapabilityRevoked {
        capability_id: String,
        revocation_id: String,
        original_lease_expires_at_tick: u64,
    },
    SloExceeded {
        observed_ms: u64,
        limit_ms: u64,
    },
    DataspaceRetractionDenied(molten_dataspace_core::continuity::ContinuityError),
}

impl core::fmt::Display for PriorityRevocationLaneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(f, "priority revocation directive field `{field}` must not be empty"),
            Self::InvalidAuthoritySignatureRef => {
                f.write_str("priority revocation directive requires a canonical blake3 authority signature ref")
            }
            Self::InvalidRevocationEpoch => f.write_str("priority revocation epoch must be positive"),
            Self::InvalidLeaseExpiryHorizon => f.write_str("original lease expiry tick must be >= issued_at_tick"),
            Self::RevocationDenylistCapacityExhausted => {
                f.write_str("priority revocation denylist capacity exhausted (fail-closed)")
            }
            Self::CapabilityRevoked {
                capability_id,
                revocation_id,
                original_lease_expires_at_tick,
            } => write!(
                f,
                "capability `{capability_id}` revoked by `{revocation_id}` before original expiry tick {original_lease_expires_at_tick}"
            ),
            Self::SloExceeded { observed_ms, limit_ms } => {
                write!(f, "priority revocation propagation {observed_ms}ms exceeded <={limit_ms}ms SLO")
            }
            Self::DataspaceRetractionDenied(err) => {
                write!(f, "continuity dataspace retraction denied: {err:?}")
            }
        }
    }
}

impl core::error::Error for PriorityRevocationLaneError {}

pub(super) fn validate_directive(
    directive: &super::PriorityRevocationDirective,
) -> Result<(), PriorityRevocationLaneError> {
    if directive.revocation_id.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("revocation_id"));
    }
    if directive.capability_id.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("capability_id"));
    }
    if directive.namespace_id.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("namespace_id"));
    }
    if directive.origin_node.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("origin_node"));
    }
    if directive.owner_session.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("owner_session"));
    }
    if directive.revoked_by_node.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("revoked_by_node"));
    }
    if directive.reason.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("reason"));
    }
    if directive.revocation_epoch == 0 {
        return Err(PriorityRevocationLaneError::InvalidRevocationEpoch);
    }
    if directive.original_lease_expires_at_tick < directive.issued_at_tick {
        return Err(PriorityRevocationLaneError::InvalidLeaseExpiryHorizon);
    }
    if !molten_core::protocol_oracle::is_content_ref(&directive.authority_signature_ref) {
        return Err(PriorityRevocationLaneError::InvalidAuthoritySignatureRef);
    }
    debug_assert!(directive.revocation_epoch > 0);
    debug_assert!(directive.original_lease_expires_at_tick >= directive.issued_at_tick);
    Ok(())
}
