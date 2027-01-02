//! Peer role promotion preflight and demotion receipts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::peering::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const PEER_PROMOTION_RECEIPT_SCHEMA: &str = "molten.peer-promotion-receipt.v1";
const PEER_DEMOTION_RECEIPT_SCHEMA: &str = "molten.peer-demotion-receipt.v1";
/// Each requested role can add a Raft-role, a missing-approval, and an out-of-scope diagnostic.
const DIAGNOSTICS_PER_REQUESTED_ROLE: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerRequest {
    pub issuer_ref: String,
    pub target_peer_ref: String,
    pub target_session_ref: String,
    pub current_roles: Vec<String>,
    pub requested_roles: Vec<String>,
    pub scope: String,
    pub promotion_authority_refs: Vec<String>,
    pub approval_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
    pub expires_at_tick: u64,
    pub at_tick: u64,
}

/// A `peer-promotion-receipt-v1` (`value`) and the roles it admits or retains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerReceipt<V = PackedValue> {
    pub decision: String,
    pub admitted_roles: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: V,
    pub receipt_ref: String,
}

impl<V> PeerReceipt<V> {
    /// The same receipt carrying `convert(value)`.
    pub fn try_map_value<W, E>(self, convert: impl FnOnce(V) -> Result<W, E>) -> Result<PeerReceipt<W>, E> {
        Ok(PeerReceipt {
            value: convert(self.value)?,
            decision: self.decision,
            admitted_roles: self.admitted_roles,
            diagnostics: self.diagnostics,
            receipt_ref: self.receipt_ref,
        })
    }
}

/// Preflights a role promotion: authority, policy, resource, freshness, revocation, Raft roles,
/// write-upgrade approval, and scope. A denial admits no role.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn preflight_peer(input: &PeerRequest) -> Result<PeerReceipt> {
    let mut diagnostics = grant_diagnostics(input);
    diagnostics.reserve(input.requested_roles.len().saturating_mul(DIAGNOSTICS_PER_REQUESTED_ROLE));
    for role in &input.requested_roles {
        diagnostics.extend(role_diagnostics(input, role));
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let admitted_roles = if decision == "pass" {
        input.requested_roles.clone()
    } else {
        Vec::new()
    };
    let value = receipt_value(
        ReceiptHeader {
            schema: PEER_PROMOTION_RECEIPT_SCHEMA,
            decision,
        },
        &admitted_roles,
        &diagnostics,
        input,
    );
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(decision == "pass" || admitted_roles.is_empty());
    Ok(PeerReceipt {
        decision: decision.to_string(),
        admitted_roles,
        diagnostics,
        receipt_ref: canonical_hash(&value),
        value,
    })
}

/// Records a demotion that keeps `retained_roles`; retaining a requested (revoked) role denies.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn demote_peer(input: &PeerRequest, retained_roles: Vec<String>) -> Result<PeerReceipt> {
    let has_revoked_role =
        retained_roles.iter().any(|role| input.requested_roles.iter().any(|requested| requested == role));
    let diagnostics = if has_revoked_role {
        vec!["demotion retained a requested revoked role".to_string()]
    } else {
        Vec::new()
    };
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = receipt_value(
        ReceiptHeader {
            schema: PEER_DEMOTION_RECEIPT_SCHEMA,
            decision,
        },
        &retained_roles,
        &diagnostics,
        input,
    );
    debug_assert_eq!(decision == "pass", !has_revoked_role);
    debug_assert_eq!(diagnostics.is_empty(), !has_revoked_role);
    Ok(PeerReceipt {
        decision: decision.to_string(),
        admitted_roles: retained_roles,
        diagnostics,
        receipt_ref: canonical_hash(&value),
        value,
    })
}

fn grant_diagnostics(input: &PeerRequest) -> Vec<String> {
    let failed = [
        (input.issuer_ref == input.target_peer_ref, "self-promotion denied"),
        (input.promotion_authority_refs.is_empty(), "missing promotion authority"),
        (input.policy_refs.is_empty(), "missing promotion policy"),
        (input.resource_refs.is_empty(), "missing promotion resource"),
        (input.at_tick > input.expires_at_tick, "stale promotion grant"),
        (
            input.revocation_refs.iter().any(|reference| reference == &input.issuer_ref),
            "revoked promotion issuer",
        ),
    ];
    failed
        .iter()
        .filter(|(is_failed, _)| *is_failed)
        .map(|(_, diagnostic)| diagnostic.to_string())
        .collect()
}

fn role_diagnostics(input: &PeerRequest, role: &str) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if is_raft_role(role) {
        diagnostics.push(format!("Raft role {role} requires separate membership admission"));
    }
    if role == "publisher" && input.current_roles.iter().any(|current| current == "subscriber") {
        diagnostics.extend(missing_approval_diagnostic("subscriber-write-upgrade", &input.approval_refs));
    }
    if !role.starts_with(&input.scope) && input.scope != "global" {
        diagnostics.push(format!("requested role {role} outside scope {}", input.scope));
    }
    diagnostics
}

fn missing_approval_diagnostic(required: &str, approvals: &[String]) -> Option<String> {
    (!approvals.iter().any(|approval| approval == required)).then(|| format!("missing approval {required}"))
}

fn is_raft_role(role: &str) -> bool {
    matches!(role, "raft-voter" | "raft-non-voter" | "raft-learner" | "linearizable-reader")
}

struct ReceiptHeader<'a> {
    schema: &'a str,
    decision: &'a str,
}

fn receipt_value(
    header: ReceiptHeader<'_>,
    roles: &[String],
    diagnostics: &[String],
    input: &PeerRequest,
) -> PackedValue {
    record("peer-promotion-receipt-v1", vec![
        string(header.schema),
        field(molten_preserves_core::view::FieldLabel("decision"), header.decision),
        field(molten_preserves_core::view::FieldLabel("target-peer-ref"), &input.target_peer_ref),
        field(molten_preserves_core::view::FieldLabel("target-session-ref"), &input.target_session_ref),
        field(molten_preserves_core::view::FieldLabel("scope"), &input.scope),
        list_field("admitted-roles", roles),
        list_field("diagnostics", diagnostics),
        field(molten_preserves_core::view::FieldLabel("side-effect-boundary"), "session-role-state-only"),
    ])
}
