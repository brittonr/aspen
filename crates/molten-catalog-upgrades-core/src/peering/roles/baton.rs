//! Peer handoff bundles and their verification receipts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::peering::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const PEER_HANDOFF_BUNDLE_SCHEMA: &str = "molten.peer-handoff-bundle.v1";
const PEER_HANDOFF_VERIFY_SCHEMA: &str = "molten.peer-handoff-verify-receipt.v1";
/// Each bundle member can add a duplicate-name and a wrong-scope diagnostic.
const DIAGNOSTICS_PER_BUNDLE_MEMBER: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerMember {
    pub name: String,
    pub member_ref: String,
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerBundle {
    pub peer_ref: String,
    pub node_ref: String,
    pub topic: String,
    pub scope: String,
    pub expires_at_tick: u64,
    pub members: Vec<PeerMember>,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerVerifyInput {
    pub bundle: PeerBundle,
    pub expected_peer_ref: String,
    pub expected_scope: String,
    pub at_tick: u64,
    pub required_member_names: Vec<String>,
}

/// A `peer-handoff-verify-receipt-v1` (`value`) and the member refs it imports as evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferReceipt<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub imported_member_refs: Vec<String>,
    pub value: V,
    pub receipt_ref: String,
}

impl<V> TransferReceipt<V> {
    /// The same receipt carrying `convert(value)`.
    pub fn try_map_value<W, E>(self, convert: impl FnOnce(V) -> Result<W, E>) -> Result<TransferReceipt<W>, E> {
        Ok(TransferReceipt {
            value: convert(self.value)?,
            decision: self.decision,
            diagnostics: self.diagnostics,
            imported_member_refs: self.imported_member_refs,
            receipt_ref: self.receipt_ref,
        })
    }
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn peer_bundle_value(bundle: &PeerBundle) -> PackedValue {
    record("peer-handoff-bundle-v1", vec![
        string(PEER_HANDOFF_BUNDLE_SCHEMA),
        field(molten_preserves_core::view::FieldLabel("peer-ref"), &bundle.peer_ref),
        field(molten_preserves_core::view::FieldLabel("node-ref"), &bundle.node_ref),
        field(molten_preserves_core::view::FieldLabel("topic"), &bundle.topic),
        field(molten_preserves_core::view::FieldLabel("scope"), &bundle.scope),
        u64_field("expires-at-tick", bundle.expires_at_tick),
        members_field(&bundle.members),
        list_field("authority-refs", &bundle.authority_refs),
        list_field("policy-refs", &bundle.policy_refs),
        list_field("resource-refs", &bundle.resource_refs),
    ])
}

/// Verifies a handoff bundle's peer, scope, freshness, and members; the receipt is evidence only.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn verify_peer(input: &PeerVerifyInput) -> Result<TransferReceipt> {
    let bundle = &input.bundle;
    let mut diagnostics = binding_diagnostics(input);
    let mut names = alloc::collections::BTreeSet::new();
    let mut imported_member_refs = Vec::with_capacity(bundle.members.len());
    diagnostics.reserve(bundle.members.len().saturating_mul(DIAGNOSTICS_PER_BUNDLE_MEMBER));
    for member in &bundle.members {
        validate_ref(&member.member_ref)?;
        if !names.insert(member.name.clone()) {
            diagnostics.push(format!("duplicate member {}", member.name));
        }
        if member.scope != bundle.scope {
            diagnostics.push(format!("member {} wrong scope", member.name));
        }
        imported_member_refs.push(member.member_ref.clone());
    }
    diagnostics.extend(
        input
            .required_member_names
            .iter()
            .filter(|required| !names.contains(*required))
            .map(|required| format!("missing bundle member {required}")),
    );
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = receipt_value(decision, &diagnostics, &imported_member_refs, bundle);
    debug_assert_eq!(imported_member_refs.len(), bundle.members.len());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    Ok(TransferReceipt {
        decision: decision.to_string(),
        diagnostics,
        imported_member_refs,
        receipt_ref: canonical_hash(&value),
        value,
    })
}

/// Input for [`as_authority_denial`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BundleDenialRequest<'a> {
    pub bundle_ref: &'a str,
    pub operation: &'a str,
}

/// The denial that a handoff bundle grants no authority for `operation`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn as_authority_denial(request: BundleDenialRequest<'_>) -> Result<TransferReceipt> {
    validate_ref(request.bundle_ref)?;
    let diagnostics = vec![format!(
        "handoff bundle {} is not authority, provenance, source-gate, retention, execution, or resource trust for {}",
        request.bundle_ref, request.operation
    )];
    let value = record("peer-handoff-verify-receipt-v1", vec![
        string(PEER_HANDOFF_VERIFY_SCHEMA),
        field(molten_preserves_core::view::FieldLabel("decision"), "deny"),
        list_field("diagnostics", &diagnostics),
        list_field("imported-member-refs", &[]),
        field(
            molten_preserves_core::view::FieldLabel("evidence-only"),
            "handoff-import-does-not-grant-operation-authority",
        ),
    ]);
    debug_assert!(!diagnostics.is_empty());
    debug_assert!(!request.bundle_ref.is_empty());
    Ok(TransferReceipt {
        decision: "deny".to_string(),
        diagnostics,
        imported_member_refs: Vec::new(),
        receipt_ref: canonical_hash(&value),
        value,
    })
}

fn binding_diagnostics(input: &PeerVerifyInput) -> Vec<String> {
    let failed = [
        (input.bundle.peer_ref != input.expected_peer_ref, "wrong peer binding"),
        (input.bundle.scope != input.expected_scope, "wrong scope binding"),
        (input.at_tick > input.bundle.expires_at_tick, "stale handoff ticket"),
    ];
    failed
        .iter()
        .filter(|(is_failed, _)| *is_failed)
        .map(|(_, diagnostic)| diagnostic.to_string())
        .collect()
}

fn receipt_value(decision: &str, diagnostics: &[String], refs: &[String], bundle: &PeerBundle) -> PackedValue {
    record("peer-handoff-verify-receipt-v1", vec![
        string(PEER_HANDOFF_VERIFY_SCHEMA),
        field(molten_preserves_core::view::FieldLabel("decision"), decision),
        field(molten_preserves_core::view::FieldLabel("peer-ref"), &bundle.peer_ref),
        field(molten_preserves_core::view::FieldLabel("scope"), &bundle.scope),
        list_field("imported-member-refs", refs),
        list_field("diagnostics", diagnostics),
        field(molten_preserves_core::view::FieldLabel("dry-run-default"), "pass"),
    ])
}

fn members_field(members: &[PeerMember]) -> PackedValue {
    let members = members
        .iter()
        .map(|member| record("member", vec![string(&member.name), string(&member.member_ref), string(&member.scope)]));
    record("members", vec![sequence(members.collect())])
}
