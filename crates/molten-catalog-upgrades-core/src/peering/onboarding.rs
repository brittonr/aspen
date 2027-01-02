//! Single-step `cluster join` peer-bootstrap admission kernel and canonical Preserves receipt.
//!
//! Pure `#![no_std]` + `alloc`: binds `(audience, target_endpoint, role, config_epoch, expiry,
//! nonce)`, rejects unsigned Iroh routing tickets (`EndpointTicket` / `BlobTicket`), enforces
//! durable single-use nonce tracking, and strictly separates peer/learner admission from Raft
//! voter promotion.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::peering::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical Preserves schema for single-step `cluster join` admission receipts.
pub const PEER_JOIN_BOOTSTRAP_RECEIPT_SCHEMA: &str = "molten.peer-join-token-admission-receipt.v1";
/// Required wire prefix for signed single-step `JoinToken` credentials.
pub const PEER_JOIN_TOKEN_WIRE_PREFIX: &str = "aspen.join-token.v2:";
/// Upper bound on diagnostics recorded in one [`PeerJoinBootstrapReceipt`].
const MAX_JOIN_BOOTSTRAP_DIAGNOSTICS: usize = 16;

/// Classification of the credential presented to single-step peer bootstrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PeerJoinCredentialKind {
    /// Signed Aspen `JoinToken` verified against cluster CA / secret.
    SignedJoinToken,
    /// Unsigned `iroh_tickets::endpoint::EndpointTicket` (MUST be rejected fail-closed).
    UnsignedEndpointTicket,
    /// Unsigned `iroh_blobs::ticket::BlobTicket` (MUST be rejected fail-closed).
    UnsignedBlobTicket,
    /// Bare Iroh transport identity without a signed join token (MUST be rejected fail-closed).
    TransportIdentityOnly,
}

/// Pure input evaluated by [`admit_peer_join_bootstrap`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerJoinBootstrapInput {
    pub audience: String,
    pub expected_audience: String,
    pub target_endpoint: String,
    pub expected_endpoint: String,
    pub requested_role: String,
    pub config_epoch: u64,
    pub expected_config_epoch: u64,
    pub expires_at_epoch: u64,
    pub now_epoch: u64,
    pub nonce_ref: String,
    pub reserved_or_consumed_nonce_refs: Vec<String>,
    pub issuer_ref: String,
    pub wire_token_prefix: String,
    pub credential_kind: PeerJoinCredentialKind,
    pub is_signature_verified: bool,
}

/// Canonical `peer-join-token-admission-receipt-v1` emitted by [`admit_peer_join_bootstrap`].
///
/// `is_voter_promotion_admitted` is unconditionally `false`: peer bootstrap admits a non-voting
/// peer/learner only and never confers Raft voter-promotion authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerJoinBootstrapReceipt<V = PackedValue> {
    pub decision: String,
    pub is_voter_promotion_admitted: bool,
    pub admitted_role: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: V,
    pub receipt_ref: String,
}

impl<V> PeerJoinBootstrapReceipt<V> {
    /// Map the carried canonical Preserves representation (`PackedValue` -> shell `IOValue`).
    pub fn try_map_value<W, E>(
        self,
        convert: impl FnOnce(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<PeerJoinBootstrapReceipt<W>, E> {
        Ok(PeerJoinBootstrapReceipt {
            value: convert(self.value)?,
            decision: self.decision,
            is_voter_promotion_admitted: self.is_voter_promotion_admitted,
            admitted_role: self.admitted_role,
            diagnostics: self.diagnostics,
            receipt_ref: self.receipt_ref,
        })
    }
}

/// Evaluate a single-step `cluster join` peer-bootstrap admission request and emit its canonical
/// Preserves receipt.
///
/// # Errors
/// Returns [`KernelError`] if `nonce_ref` or `issuer_ref` is not a canonical `blake3:` content
/// ref or if diagnostic count bounds are exceeded.
pub fn admit_peer_join_bootstrap(input: &PeerJoinBootstrapInput) -> Result<PeerJoinBootstrapReceipt> {
    validate_ref(&input.nonce_ref)?;
    validate_ref(&input.issuer_ref)?;

    let diagnostics = collect_join_diagnostics(input)?;
    let is_admitted = diagnostics.is_empty();
    let decision = if is_admitted { "pass" } else { "deny" };
    let admitted_role = is_admitted.then(|| input.requested_role.clone());
    let value = build_join_receipt_value(decision, admitted_role.as_deref(), &diagnostics, input);
    let receipt_ref = canonical_hash(&value);

    Ok(PeerJoinBootstrapReceipt {
        decision: String::from(decision),
        is_voter_promotion_admitted: false,
        admitted_role,
        diagnostics,
        value,
        receipt_ref,
    })
}

fn collect_join_diagnostics(input: &PeerJoinBootstrapInput) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    match input.credential_kind {
        PeerJoinCredentialKind::SignedJoinToken => {}
        PeerJoinCredentialKind::UnsignedEndpointTicket => {
            diagnostics
                .push(String::from("unsigned iroh_tickets::endpoint::EndpointTicket rejected as join credential"));
        }
        PeerJoinCredentialKind::UnsignedBlobTicket => {
            diagnostics.push(String::from("unsigned iroh_blobs::ticket::BlobTicket rejected as join credential"));
        }
        PeerJoinCredentialKind::TransportIdentityOnly => {
            diagnostics.push(String::from("transport identity alone is not cluster join authority"));
        }
    }

    if !input.is_signature_verified {
        diagnostics.push(String::from("join token signature or integrity digest not verified"));
    }
    if input.wire_token_prefix != PEER_JOIN_TOKEN_WIRE_PREFIX {
        diagnostics.push(String::from("join token missing authenticated aspen.join-token.v2 prefix"));
    }
    if input.audience.trim().is_empty() || input.audience != input.expected_audience {
        diagnostics.push(format!(
            "join token audience `{}` does not match expected `{}`",
            input.audience, input.expected_audience
        ));
    }
    if input.target_endpoint.trim().is_empty() || input.target_endpoint != input.expected_endpoint {
        diagnostics.push(format!(
            "join token target_endpoint `{}` does not match expected `{}`",
            input.target_endpoint, input.expected_endpoint
        ));
    }
    if input.config_epoch == 0 || input.config_epoch != input.expected_config_epoch {
        diagnostics.push(format!(
            "join token config_epoch {} does not match expected {}",
            input.config_epoch, input.expected_config_epoch
        ));
    }
    if input.expires_at_epoch == 0 || input.now_epoch >= input.expires_at_epoch {
        diagnostics.push(format!("join token expired at epoch {} (now {})", input.expires_at_epoch, input.now_epoch));
    }
    if input.reserved_or_consumed_nonce_refs.iter().any(|seen| seen == &input.nonce_ref) {
        diagnostics.push(String::from("join token nonce already durably reserved or consumed"));
    }
    diagnostics.extend(bootstrap_role_diagnostic(&input.requested_role));
    ensure_count_at_most(diagnostics.len(), MAX_JOIN_BOOTSTRAP_DIAGNOSTICS, "peer join bootstrap diagnostics")?;
    debug_assert!(diagnostics.len() <= MAX_JOIN_BOOTSTRAP_DIAGNOSTICS);
    debug_assert!(input.is_signature_verified || !diagnostics.is_empty());
    Ok(diagnostics)
}

fn bootstrap_role_diagnostic(role: &str) -> Option<String> {
    match role {
        "learner" | "witness" | "worker" => None,
        "voter" | "raft-voter" | "raft_voter" | "raft-promoter" | "promoter" | "consensus-voter" => {
            Some(String::from("join token cannot confer Raft voter promotion authority"))
        }
        other => Some(format!("unsupported peer join bootstrap role `{other}`")),
    }
}

fn build_join_receipt_value(
    decision: &str,
    admitted_role: Option<&str>,
    diagnostics: &[String],
    input: &PeerJoinBootstrapInput,
) -> PackedValue {
    record("peer-join-token-admission-receipt-v1", vec![
        string(PEER_JOIN_BOOTSTRAP_RECEIPT_SCHEMA),
        field(molten_preserves_core::view::FieldLabel("decision"), decision),
        field(molten_preserves_core::view::FieldLabel("audience"), &input.audience),
        field(molten_preserves_core::view::FieldLabel("target-endpoint"), &input.target_endpoint),
        field(molten_preserves_core::view::FieldLabel("requested-role"), &input.requested_role),
        field(molten_preserves_core::view::FieldLabel("admitted-role"), admitted_role.unwrap_or("none")),
        u64_field("config-epoch", input.config_epoch),
        u64_field("expires-at-epoch", input.expires_at_epoch),
        field(molten_preserves_core::view::FieldLabel("nonce-ref"), &input.nonce_ref),
        field(molten_preserves_core::view::FieldLabel("issuer-ref"), &input.issuer_ref),
        field(molten_preserves_core::view::FieldLabel("voter-promotion-granted"), "false"),
        field(molten_preserves_core::view::FieldLabel("side-effect-boundary"), "peer-learner-onboarding-only"),
        list_field("diagnostics", diagnostics),
    ])
}
