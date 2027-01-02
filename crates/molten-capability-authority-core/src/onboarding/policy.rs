//! Bootstrap join roles, fail-closed denials, unsigned Iroh routing ticket rejection, and
//! durable nonce record types.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Non-voting peer onboarding role permitted by a [`JoinToken`].
///
/// Strictly excludes Raft voter promotion: voter promotion is a separately admitted Raft
/// reconfiguration step and can never be represented by [`BootstrapJoinRole`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum BootstrapJoinRole {
    Learner,
    Witness,
    Worker,
}

impl BootstrapJoinRole {
    /// Canonical lowercase role label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Learner => "learner",
            Self::Witness => "witness",
            Self::Worker => "worker",
        }
    }

    /// Parse a canonical bootstrap role string, explicitly denying Raft voter-promotion roles.
    ///
    /// # Errors
    /// Returns [`JoinTokenDenial::VoterPromotionForbidden`] for voter/promoter role requests and
    /// [`JoinTokenDenial::UnsupportedRole`] for unknown roles.
    pub fn parse(raw: &str) -> core::result::Result<Self, JoinTokenDenial> {
        match raw {
            "learner" => Ok(Self::Learner),
            "witness" => Ok(Self::Witness),
            "worker" => Ok(Self::Worker),
            "voter" | "raft-voter" | "raft_voter" | "raft-promoter" | "promoter" | "consensus-voter" => {
                Err(JoinTokenDenial::VoterPromotionForbidden)
            }
            _ => Err(JoinTokenDenial::UnsupportedRole),
        }
    }
}

/// Fail-closed denial produced by [`JoinToken`] decoding, verification, or durable nonce
/// consumption.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum JoinTokenDenial {
    UnsignedRoutingTicketRejected { ticket_kind: &'static str },
    VoterPromotionForbidden,
    UnsupportedRole,
    MalformedWireToken(&'static str),
    InvalidField(&'static str),
    WireDomainMismatch,
    AudienceMismatch,
    TargetEndpointMismatch,
    ConfigEpochMismatch { expected_epoch: u64, actual_epoch: u64 },
    DigestVerificationFailed,
    TokenExpired { expired_at_epoch: u64, now_epoch: u64 },
    NonceAlreadyReserved,
    NonceReplay,
    TokenIdReplay,
    ReservationMismatch,
    LedgerFull,
}

impl core::fmt::Display for JoinTokenDenial {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnsignedRoutingTicketRejected { ticket_kind } => {
                write!(formatter, "unsigned Iroh routing ticket ({ticket_kind}) rejected as join credential")
            }
            Self::VoterPromotionForbidden => {
                formatter.write_str("cluster join token cannot confer Raft voter promotion authority")
            }
            Self::UnsupportedRole => formatter.write_str("unsupported bootstrap join role"),
            Self::MalformedWireToken(reason) => write!(formatter, "malformed join token wire format: {reason}"),
            Self::InvalidField(reason) => formatter.write_str(reason),
            Self::WireDomainMismatch => formatter.write_str("join token trust wire_domain mismatch"),
            Self::AudienceMismatch => formatter.write_str("join token audience mismatch"),
            Self::TargetEndpointMismatch => formatter.write_str("join token target_endpoint mismatch"),
            Self::ConfigEpochMismatch {
                expected_epoch,
                actual_epoch,
            } => write!(formatter, "join token config_epoch mismatch: expected {expected_epoch}, got {actual_epoch}"),
            Self::DigestVerificationFailed => formatter.write_str("join token integrity digest mismatch"),
            Self::TokenExpired {
                expired_at_epoch,
                now_epoch,
            } => write!(formatter, "join token expired at epoch {expired_at_epoch} (now {now_epoch})"),
            Self::NonceAlreadyReserved => formatter.write_str("join token nonce is already durably reserved"),
            Self::NonceReplay => formatter.write_str("join token nonce has already been durably consumed"),
            Self::TokenIdReplay => formatter.write_str("join token_id has already been reserved or consumed"),
            Self::ReservationMismatch => formatter.write_str("durable nonce reservation does not match active entry"),
            Self::LedgerFull => formatter.write_str("durable join-token nonce ledger is at capacity"),
        }
    }
}

impl core::error::Error for JoinTokenDenial {}

/// Reject unsigned `iroh_tickets::endpoint::EndpointTicket` and `iroh_blobs::ticket::BlobTicket`
/// payloads before join-token decoding.
///
/// # Errors
/// Returns [`JoinTokenDenial::UnsignedRoutingTicketRejected`] when `raw` matches an unsigned Iroh
/// endpoint or blob routing ticket encoding.
pub fn reject_unsigned_iroh_ticket(raw: &str) -> core::result::Result<(), JoinTokenDenial> {
    let trimmed = raw.trim();
    if trimmed.starts_with(JOIN_TOKEN_WIRE_PREFIX) {
        return Ok(());
    }
    const ENDPOINT_PREFIXES: [&str; 4] = ["endpoint", "node", "iroh-endpoint:", "iroh-node:"];
    const ENDPOINT_MARKERS: [&str; 3] = ["EndpointTicket", "\"endpoint_addr\"", "\"node_addr\""];
    const BLOB_PREFIXES: [&str; 2] = ["blob", "iroh-blob:"];
    const BLOB_MARKERS: [&str; 3] = ["BlobTicket", "\"blob_format\"", "\"hash_and_format\""];

    let lowered = trimmed.to_ascii_lowercase();
    let is_endpoint_ticket = ENDPOINT_PREFIXES.iter().any(|prefix| lowered.starts_with(prefix))
        || ENDPOINT_MARKERS.iter().any(|marker| trimmed.contains(marker));
    if is_endpoint_ticket {
        return Err(JoinTokenDenial::UnsignedRoutingTicketRejected {
            ticket_kind: "iroh_tickets::endpoint::EndpointTicket",
        });
    }
    let is_blob_ticket = BLOB_PREFIXES.iter().any(|prefix| lowered.starts_with(prefix))
        || BLOB_MARKERS.iter().any(|marker| trimmed.contains(marker));
    if is_blob_ticket {
        return Err(JoinTokenDenial::UnsignedRoutingTicketRejected {
            ticket_kind: "iroh_blobs::ticket::BlobTicket",
        });
    }
    debug_assert!(!is_endpoint_ticket);
    debug_assert!(!is_blob_ticket);
    Ok(())
}

/// Lifecycle state of a durably recorded join-token nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum NonceDisposition {
    /// Durably reserved before credential provisioning; blocks concurrent and post-restart replay.
    Reserved,
    /// Durably consumed after peer credentials were provisioned.
    Consumed,
}

/// Persistable single-use nonce record written durably by the shell (Redb/Raft) before credential
/// issuance and rehydrated on restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableNonceRecord {
    pub nonce_blake3: String,
    pub token_id: String,
    pub audience: String,
    pub node_id: String,
    pub role: BootstrapJoinRole,
    pub config_epoch: u64,
    pub reserved_at_epoch: u64,
    pub consumed_at_epoch: Option<u64>,
    pub token_digest_blake3: String,
    pub disposition: NonceDisposition,
}

/// Receipt produced when a reserved [`JoinToken`] nonce is durably committed.
///
/// Always records `is_voter_promotion_admitted == false`: joining admits a non-voting peer only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinAdmissionReceipt {
    pub token_id: String,
    pub audience: String,
    pub target_endpoint: String,
    pub node_id: String,
    pub admitted_role: BootstrapJoinRole,
    pub config_epoch: u64,
    pub nonce_blake3: String,
    pub token_digest_blake3: String,
    pub committed_at_epoch: u64,
    pub is_voter_promotion_admitted: bool,
}

/// Configuration for initializing a [`DurableNonceLedger`].
pub struct DurableNonceLedgerConfig<'a> {
    pub audience: &'a str,
    pub target_endpoint: &'a str,
    pub wire_domain: &'a str,
    pub cluster_secret_ref: &'a str,
}

/// Caller-supplied request context when reserving a [`JoinToken`] nonce.
pub struct JoinRedemptionRequest<'a> {
    pub node_id: &'a str,
    pub expected_config_epoch: u64,
    pub now_epoch: u64,
}
