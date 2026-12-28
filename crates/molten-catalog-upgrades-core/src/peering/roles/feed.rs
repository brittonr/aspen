//! Read-only peer subscription grants and projection admission receipts.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::peering::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const SUBSCRIPTION_GRANT_SCHEMA: &str = "molten.peer-subscription-grant.v1";
const SUBSCRIPTION_PROJECTION_SCHEMA: &str = "molten.peer-subscription-projection-receipt.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionGrant {
    pub holder_ref: String,
    pub resource_ref: String,
    pub projection_kind: String,
    pub egress_policy_ref: String,
    pub redaction_profile: String,
    pub resource_limit: u64,
    pub expires_at_tick: u64,
    pub revoked_refs: Vec<String>,
    pub read_authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionRequest {
    pub holder_ref: String,
    pub operation: String,
    pub projection_kind: String,
    pub at_tick: u64,
    pub item_count: u64,
    pub required_authority_ref: String,
    pub required_policy_ref: String,
    pub required_resource_ref: String,
    pub requested_scope: String,
    pub contains_sensitive_content: bool,
}

/// A `peer-subscription-projection-receipt-v1` (`value`) and its decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionReceipt<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: V,
    pub receipt_ref: String,
}

impl<V> ProjectionReceipt<V> {
    /// The same receipt carrying `convert(value)`.
    pub fn try_map_value<W, E>(self, convert: impl FnOnce(V) -> Result<W, E>) -> Result<ProjectionReceipt<W>, E> {
        Ok(ProjectionReceipt {
            value: convert(self.value)?,
            decision: self.decision,
            diagnostics: self.diagnostics,
            receipt_ref: self.receipt_ref,
        })
    }
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn subscription_grant_value(grant: &SubscriptionGrant) -> PackedValue {
    record("peer-subscription-grant-v1", vec![
        string(SUBSCRIPTION_GRANT_SCHEMA),
        field("holder-ref", &grant.holder_ref),
        field("resource-ref", &grant.resource_ref),
        field("projection-kind", &grant.projection_kind),
        field("egress-policy-ref", &grant.egress_policy_ref),
        field("redaction-profile", &grant.redaction_profile),
        u64_field("resource-limit", grant.resource_limit),
        u64_field("expires-at-tick", grant.expires_at_tick),
        list_field("revoked-refs", &grant.revoked_refs),
        list_field("read-authority-refs", &grant.read_authority_refs),
        list_field("policy-refs", &grant.policy_refs),
        list_field("resource-refs", &grant.resource_refs),
        list_field("scopes", &grant.scopes),
    ])
}

/// Admits a read-only projection under a subscription grant: holder, operation, kind, freshness,
/// limit, redaction, and authority, policy, resource, scope, and relay membership.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn validate_subscription_projection(
    grant: &SubscriptionGrant,
    request: &ProjectionRequest,
) -> Result<ProjectionReceipt> {
    let mut diagnostics = request_diagnostics(grant, request);
    diagnostics.extend(membership_diagnostics(grant, request));
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = receipt_value(decision, &diagnostics, grant, request);
    Ok(ProjectionReceipt {
        decision: decision.to_string(),
        diagnostics,
        receipt_ref: canonical_hash(&value),
        value,
    })
}

fn request_diagnostics(grant: &SubscriptionGrant, request: &ProjectionRequest) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if grant.holder_ref != request.holder_ref {
        diagnostics.push("holder mismatch".to_string());
    }
    if request.operation != "read" && request.operation != "project" {
        diagnostics.push(format!("read-only grant cannot perform {}", request.operation));
    }
    let failed = [
        (grant.projection_kind != request.projection_kind, "projection kind mismatch"),
        (request.at_tick > grant.expires_at_tick, "subscription grant expired"),
        (request.item_count > grant.resource_limit, "subscription resource limit exceeded"),
        (
            request.contains_sensitive_content && grant.redaction_profile == "none",
            "sensitive content requires redaction",
        ),
    ];
    diagnostics.extend(failed.iter().filter(|(is_failed, _)| *is_failed).map(|(_, diagnostic)| diagnostic.to_string()));
    diagnostics
}

fn membership_diagnostics(grant: &SubscriptionGrant, request: &ProjectionRequest) -> Vec<String> {
    let mut diagnostics = Vec::new();
    diagnostics.extend(missing_member_diagnostic(
        "read authority",
        &request.required_authority_ref,
        &grant.read_authority_refs,
    ));
    diagnostics.extend(missing_member_diagnostic("policy", &request.required_policy_ref, &grant.policy_refs));
    diagnostics.extend(missing_member_diagnostic("resource", &request.required_resource_ref, &grant.resource_refs));
    diagnostics.extend(missing_member_diagnostic("scope", &request.requested_scope, &grant.scopes));
    if matches!(request.operation.as_str(), "relay" | "republish" | "sync-import") {
        diagnostics.extend(missing_member_diagnostic("attenuated relay scope", &request.operation, &grant.scopes));
    }
    diagnostics
}

fn missing_member_diagnostic(label: &str, required: &str, available: &[String]) -> Option<String> {
    (!available.iter().any(|value| value == required)).then(|| format!("missing {label} {required}"))
}

fn receipt_value(
    decision: &str,
    diagnostics: &[String],
    grant: &SubscriptionGrant,
    request: &ProjectionRequest,
) -> PackedValue {
    record("peer-subscription-projection-receipt-v1", vec![
        string(SUBSCRIPTION_PROJECTION_SCHEMA),
        field("decision", decision),
        field("holder-ref", &request.holder_ref),
        field("resource-ref", &grant.resource_ref),
        field("operation", &request.operation),
        field("projection-kind", &request.projection_kind),
        list_field("diagnostics", diagnostics),
        field("authority-boundary", "subscriber-receipt-is-not-consensus-or-write-authority"),
    ])
}
