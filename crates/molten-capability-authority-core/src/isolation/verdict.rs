//! Typed fail-closed denials for trust-domain anchor verification and wire admission.
// r[impl molten.authority.trust_domain_isolation]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Typed fail-closed denial produced by trust-anchor verification or wire admission.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TrustDomainDenial {
    UnsignedProductionSourceRejected,
    NonLoopbackDevListener,
    IsolatedDevStorageRequired,
    InvalidField(&'static str),
    InvalidCanonicalRef {
        field: &'static str,
    },
    CrossDomainWireToken {
        expected_domain: &'static str,
        actual_domain: &'static str,
    },
    CrossClusterWireToken {
        expected_cluster_id: String,
        actual_cluster_id: String,
    },
    MalformedWireToken(&'static str),
    TokenExpired {
        expired_at_secs: u64,
        now_secs: u64,
    },
    DigestVerificationFailed,
}

impl core::fmt::Display for TrustDomainDenial {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnsignedProductionSourceRejected => {
                formatter.write_str("unsigned build cannot mint a ProductionTrustAnchor")
            }
            Self::NonLoopbackDevListener => {
                formatter.write_str("dev-ephemeral cluster requires an explicit loopback-only listener")
            }
            Self::IsolatedDevStorageRequired => {
                formatter.write_str("dev-ephemeral state_root_ref and keyring_ref must be distinct isolated refs")
            }
            Self::InvalidField(message) => formatter.write_str(message),
            Self::InvalidCanonicalRef { field } => write!(formatter, "invalid canonical blake3 ref for {field}"),
            Self::CrossDomainWireToken {
                expected_domain,
                actual_domain,
            } => write!(formatter, "cross-domain wire token denied: expected {expected_domain}, got {actual_domain}"),
            Self::CrossClusterWireToken {
                expected_cluster_id,
                actual_cluster_id,
            } => write!(
                formatter,
                "cross-cluster wire token denied: expected {expected_cluster_id}, got {actual_cluster_id}"
            ),
            Self::MalformedWireToken(reason) => write!(formatter, "malformed trust wire token: {reason}"),
            Self::TokenExpired {
                expired_at_secs,
                now_secs,
            } => write!(formatter, "trust wire token expired at {expired_at_secs} (now {now_secs})"),
            Self::DigestVerificationFailed => formatter.write_str("trust wire token MAC verification failed"),
        }
    }
}

impl core::error::Error for TrustDomainDenial {}
