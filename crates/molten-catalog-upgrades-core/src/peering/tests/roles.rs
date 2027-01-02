//! Handoff, promotion, and subscription behavior moved from the shell's tests.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use super::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const CURRENT_TICK: u64 = 5;
const STALE_TICK: u64 = 6;
const LIMIT: u64 = 8;

#[test]
fn handoff_verifies_expected_members() {
    let input = verify_input(bundle(vec![member("ticket"), member("authority")]), CURRENT_TICK);
    let receipt = verify_peer(&input).expect("verify handoff");
    assert_eq!(receipt.decision, "pass");
    assert_eq!(receipt.imported_member_refs.len(), input.required_member_names.len());
}

#[test]
fn handoff_denies_missing_duplicate_stale_and_wrong_scope() {
    let mut bundle = bundle(vec![member("ticket"), member("ticket")]);
    bundle.members[0].scope = "wrong".to_string();
    let receipt = verify_peer(&verify_input(bundle, STALE_TICK)).expect("verify handoff");
    assert_eq!(receipt.decision, "deny");
    assert_eq!(receipt.diagnostics, vec![
        "stale handoff ticket".to_string(),
        "member ticket wrong scope".to_string(),
        "duplicate member ticket".to_string(),
        "missing bundle member authority".to_string(),
    ]);
}

#[test]
fn handoff_bundle_is_not_authority() {
    let bundle_ref = ref_for("bundle");
    let receipt = as_authority_denial(BundleDenialRequest {
        bundle_ref: &bundle_ref,
        operation: "retention-delete",
    })
    .expect("denial");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics[0].contains("not authority"));
    assert_eq!(receipt.receipt_ref, canonical_hash(&receipt.value));
}

#[test]
fn handoff_refuses_malformed_member_refs() {
    let mut bundle = bundle(vec![member("ticket")]);
    bundle.members[0].member_ref = "ticket".to_string();
    let error = verify_peer(&verify_input(bundle, CURRENT_TICK)).expect_err("member ref");
    assert_eq!(error.to_string(), "content ref must start with blake3:, got ticket");
}

#[test]
fn scoped_promotion_passes_with_authority_and_approval() {
    let mut request = request(vec!["node.publisher".to_string()], CURRENT_TICK);
    request.approval_refs = vec!["subscriber-write-upgrade".to_string()];
    let receipt = preflight_peer(&request).expect("promotion");
    assert_eq!((receipt.decision, receipt.admitted_roles), ("pass".to_string(), request.requested_roles));
}

#[test]
fn self_raft_and_stale_promotion_grants_deny() {
    let mut request = request(vec!["raft-voter".to_string(), "publisher".to_string()], STALE_TICK);
    request.issuer_ref = request.target_peer_ref.clone();
    request.promotion_authority_refs.clear();
    let receipt = preflight_peer(&request).expect("promotion");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.admitted_roles.is_empty());
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("self-promotion")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("Raft role")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("missing promotion authority")));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("missing approval")));
}

#[test]
fn demotion_drops_requested_grants() {
    let request = request(vec!["node.publisher".to_string()], CURRENT_TICK);
    let receipt = demote_peer(&request, vec!["subscriber".to_string()]).expect("demotion");
    assert_eq!((receipt.decision, receipt.admitted_roles), ("pass".to_string(), vec!["subscriber".to_string()]));
    let retained = demote_peer(&request, vec!["node.publisher".to_string()]).expect("retained demotion");
    assert_eq!(retained.decision, "deny");
}

#[test]
fn projection_passes_with_read_evidence() {
    let receipt = validate_subscription_projection(
        &grant(),
        &projection(
            "read",
            ProjectionLoad {
                at_tick: 2,
                item_count: LIMIT,
            },
            false,
        ),
    )
    .expect("projection");
    assert_eq!(receipt.decision, "pass");
}

#[test]
fn projection_denies_write_upgrade_and_sensitive_egress() {
    let mut grant = grant();
    grant.redaction_profile = "none".to_string();
    let receipt = validate_subscription_projection(
        &grant,
        &projection(
            "publish",
            ProjectionLoad {
                at_tick: 3,
                item_count: LIMIT + 1,
            },
            true,
        ),
    )
    .expect("projection");
    assert_eq!(receipt.decision, "deny");
    assert_eq!(receipt.diagnostics, vec![
        "read-only grant cannot perform publish".to_string(),
        "subscription grant expired".to_string(),
        "subscription resource limit exceeded".to_string(),
        "sensitive content requires redaction".to_string(),
    ]);
}

#[test]
fn relay_projection_requires_an_attenuated_relay_scope() {
    let mut grant = grant();
    let receipt = validate_subscription_projection(
        &grant,
        &projection(
            "relay",
            ProjectionLoad {
                at_tick: 2,
                item_count: LIMIT,
            },
            false,
        ),
    )
    .expect("relay");
    assert!(receipt.diagnostics.contains(&"missing attenuated relay scope relay".to_string()));
    grant.scopes.push("relay".to_string());
    let receipt = validate_subscription_projection(
        &grant,
        &projection(
            "relay",
            ProjectionLoad {
                at_tick: 2,
                item_count: LIMIT,
            },
            false,
        ),
    )
    .expect("relay");
    assert_eq!(receipt.diagnostics, vec!["read-only grant cannot perform relay".to_string()]);
}

fn verify_input(bundle: PeerBundle, at_tick: u64) -> PeerVerifyInput {
    PeerVerifyInput {
        bundle,
        expected_peer_ref: ref_for("peer"),
        expected_scope: "node-control".to_string(),
        at_tick,
        required_member_names: vec!["ticket".to_string(), "authority".to_string()],
    }
}

fn bundle(members: Vec<PeerMember>) -> PeerBundle {
    PeerBundle {
        peer_ref: ref_for("peer"),
        node_ref: ref_for("node"),
        topic: "node-control".to_string(),
        scope: "node-control".to_string(),
        expires_at_tick: CURRENT_TICK,
        members,
        authority_refs: vec![ref_for("authority")],
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource")],
    }
}

fn member(name: &str) -> PeerMember {
    PeerMember {
        name: name.to_string(),
        member_ref: ref_for(name),
        scope: "node-control".to_string(),
    }
}

fn request(requested_roles: Vec<String>, at_tick: u64) -> PeerRequest {
    PeerRequest {
        issuer_ref: ref_for("issuer"),
        target_peer_ref: ref_for("peer"),
        target_session_ref: ref_for("session"),
        current_roles: vec!["subscriber".to_string()],
        requested_roles,
        scope: "node".to_string(),
        promotion_authority_refs: vec![ref_for("authority")],
        approval_refs: Vec::new(),
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource")],
        revocation_refs: Vec::new(),
        expires_at_tick: CURRENT_TICK,
        at_tick,
    }
}

fn grant() -> SubscriptionGrant {
    SubscriptionGrant {
        holder_ref: ref_for("holder"),
        resource_ref: ref_for("resource"),
        projection_kind: "catalog".to_string(),
        egress_policy_ref: ref_for("egress"),
        redaction_profile: "public".to_string(),
        max_items: LIMIT,
        expires_at_tick: 2,
        revoked_refs: Vec::new(),
        read_authority_refs: vec![ref_for("read-authority")],
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource-policy")],
        scopes: vec!["catalog-read".to_string()],
    }
}

struct ProjectionLoad {
    at_tick: u64,
    item_count: u64,
}

fn projection(operation: &str, load: ProjectionLoad, is_sensitive: bool) -> ProjectionRequest {
    ProjectionRequest {
        holder_ref: ref_for("holder"),
        operation: operation.to_string(),
        projection_kind: "catalog".to_string(),
        at_tick: load.at_tick,
        item_count: load.item_count,
        required_authority_ref: ref_for("read-authority"),
        required_policy_ref: ref_for("policy"),
        required_resource_ref: ref_for("resource-policy"),
        requested_scope: "catalog-read".to_string(),
        contains_sensitive_content: is_sensitive,
    }
}
