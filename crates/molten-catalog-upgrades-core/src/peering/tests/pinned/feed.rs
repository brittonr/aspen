//! Subscription grant and projection receipt refs.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use crate::peering::tests::*;
use crate::peering::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Receipt ref, decision, and diagnostics of a projection receipt.
type ProjectionPins<'a> = (&'a str, &'a str, &'a [&'a str]);

fn assert_projection(grant: &SubscriptionGrant, request: &ProjectionRequest, expected: ProjectionPins<'_>) {
    let receipt = validate_subscription_projection(grant, request).expect("projection");
    assert_eq!(canonical_hash(&receipt.value), receipt.receipt_ref);
    let diagnostics = receipt.diagnostics.iter().map(String::as_str).collect::<Vec<_>>();
    let actual = (receipt.receipt_ref.as_str(), receipt.decision.as_str(), diagnostics);
    assert_eq!(actual, (expected.0, expected.1, expected.2.to_vec()));
}

#[test]
fn subscription_grant_value_matches_the_shell() {
    assert_eq!(
        canonical_hash(&subscription_grant_value(&grant())),
        "blake3:f7e8dadd67102c3bc9a3d5d72c1c973208d9ad0e4c7dc9e455ff02e70502ff29"
    );
}

#[test]
fn projection_receipts_match_the_shell() {
    assert_projection(
        &grant(),
        &projection("read"),
        ("blake3:55569beaf1af7477963089179ef4c39f9d50b4e86a657c3b14b114e86b09a54f", "pass", &[]),
    );
    assert_projection(
        &grant(),
        &projection("relay"),
        ("blake3:066b99d75371f469ea9b79714518cf4068e026399d00eb70bae2ae73ee902c09", "deny", &[
            "read-only grant cannot perform relay",
        ]),
    );
    let mut loose = grant();
    loose.redaction_profile = "none".to_string();
    loose.holder_ref = ref_for("other");
    loose.projection_kind = "jobs".to_string();
    let mut request = projection("sync-import");
    request.at_tick = 3;
    request.item_count = 9;
    request.requested_scope = "catalog-write".to_string();
    request.required_policy_ref = ref_for("missing-policy");
    assert_projection(
        &loose,
        &request,
        ("blake3:d0fb9cd98a8417cea5a8f7ad4718f05f87eb700080c9f15e164e05f553bb3c56", "deny", &[
            "holder mismatch",
            "read-only grant cannot perform sync-import",
            "projection kind mismatch",
            "subscription grant expired",
            "subscription resource limit exceeded",
            "sensitive content requires redaction",
            "missing policy blake3:e7a444ee3b822d942d1d06d2ec56afb629876be545dfbba68e3c18a733d3863c",
            "missing scope catalog-write",
            "missing attenuated relay scope sync-import",
        ]),
    );
}

fn grant() -> SubscriptionGrant {
    SubscriptionGrant {
        holder_ref: ref_for("holder"),
        resource_ref: ref_for("resource"),
        projection_kind: "catalog".to_string(),
        egress_policy_ref: ref_for("egress"),
        redaction_profile: "public".to_string(),
        resource_limit: 8,
        expires_at_tick: 2,
        revoked_refs: vec![ref_for("revoked")],
        read_authority_refs: vec![ref_for("read-authority")],
        policy_refs: vec![ref_for("policy")],
        resource_refs: vec![ref_for("resource-policy")],
        scopes: vec!["catalog-read".to_string(), "relay".to_string()],
    }
}

fn projection(operation: &str) -> ProjectionRequest {
    ProjectionRequest {
        holder_ref: ref_for("holder"),
        operation: operation.to_string(),
        projection_kind: "catalog".to_string(),
        at_tick: 2,
        item_count: 8,
        required_authority_ref: ref_for("read-authority"),
        required_policy_ref: ref_for("policy"),
        required_resource_ref: ref_for("resource-policy"),
        requested_scope: "catalog-read".to_string(),
        contains_sensitive_content: true,
    }
}
