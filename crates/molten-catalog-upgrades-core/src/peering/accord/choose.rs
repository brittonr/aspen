//! Deterministic feature selection and join admission between two handshakes.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::encode::*;
use super::rules::*;
use super::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Remote joins split by whether a local capability offer admits them.
struct JoinSplit {
    admitted: Vec<JoinRequest>,
    denied: Vec<JoinRequest>,
}

/// Negotiates a local and a remote handshake under `policy`: the agreement passes only without an
/// unsafe downgrade and with every remote join admitted by a local capability offer.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn negotiate_peers(
    local_value: &PackedValue,
    remote_value: &PackedValue,
    policy: &NegotiationPolicy,
) -> Result<PeerAgreement> {
    let local = parse_handshake(local_value)?;
    let remote = parse_handshake(remote_value)?;
    let (selected_features, diagnostics) = select_features(&local.features, &remote.features, policy)?;
    let resource_limits = bound_limits(&local.resource_limits, &remote.resource_limits, policy);
    ensure_at_most(
        super::rules::CountBound {
            actual: remote.requested_joins.len(),
            maximum: MAX_PEER_JOIN_REQUESTS,
        },
        "remote requested joins",
    )?;
    let accepted_capabilities = remote.capability_offers.clone();
    let joins = split_joins(&remote.requested_joins, &local.capability_offers)?;
    let decision = if diagnostics.is_empty() && joins.denied.is_empty() {
        "pass"
    } else {
        "fail"
    };
    let value = agreement_value(&AgreementValueInput {
        decision,
        local: &local,
        remote: &remote,
        selected_features: &selected_features,
        admitted_joins: &joins.admitted,
        denied_joins: &joins.denied,
        accepted_capabilities: &accepted_capabilities,
        resource_limits: &resource_limits,
    });
    let agreement_ref = canonical_hash(&value);
    let receipt_value = bootstrap_receipt_value(&ReceiptValueInput {
        operation: "negotiate",
        decision,
        local_handshake_ref: &local.handshake_ref,
        remote_handshake_ref: &remote.handshake_ref,
        agreement_ref: Some(&agreement_ref),
        admitted_joins: &joins.admitted,
        denied_joins: &joins.denied,
        diagnostics: &diagnostics,
    });
    debug_assert!(!agreement_ref.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty() && joins.denied.is_empty());
    Ok(PeerAgreement {
        agreement_ref,
        decision: decision.to_string(),
        local_handshake_ref: local.handshake_ref,
        remote_handshake_ref: remote.handshake_ref,
        selected_features,
        admitted_joins: joins.admitted,
        denied_joins: joins.denied,
        accepted_capabilities,
        resource_limits,
        receipt_ref: canonical_hash(&receipt_value),
        receipt_value,
        value,
    })
}

fn bound_limits(local: &ResourceLimits, remote: &ResourceLimits, policy: &NegotiationPolicy) -> ResourceLimits {
    ResourceLimits {
        max_inflight: local.max_inflight.min(remote.max_inflight).min(policy.max_inflight),
        max_bytes: local.max_bytes.min(remote.max_bytes).min(policy.max_bytes),
        max_topics: local.max_topics.min(remote.max_topics).min(policy.max_topics),
        max_jobs: local.max_jobs.min(remote.max_jobs).min(policy.max_jobs),
    }
}

fn split_joins(requested: &[JoinRequest], offers: &[CapabilityOffer]) -> Result<JoinSplit> {
    let mut admitted = Vec::with_capacity(requested.len());
    let mut denied = Vec::with_capacity(requested.len());
    for join in requested {
        if join_admitted(join, offers) {
            ensure_at_most(
                super::rules::CountBound {
                    actual: admitted.len().saturating_add(1),
                    maximum: MAX_PEER_JOIN_REQUESTS,
                },
                "admitted joins",
            )?;
            admitted.push(join.clone());
        } else {
            ensure_at_most(
                super::rules::CountBound {
                    actual: denied.len().saturating_add(1),
                    maximum: MAX_PEER_JOIN_REQUESTS,
                },
                "denied joins",
            )?;
            denied.push(join.clone());
        }
    }
    debug_assert_eq!(admitted.len().saturating_add(denied.len()), requested.len());
    debug_assert!(admitted.len() <= MAX_PEER_JOIN_REQUESTS && denied.len() <= MAX_PEER_JOIN_REQUESTS);
    Ok(JoinSplit { admitted, denied })
}

fn select_features(
    local: &FeatureVector,
    remote: &FeatureVector,
    policy: &NegotiationPolicy,
) -> Result<(FeatureVector, Vec<String>)> {
    let runtime_versions =
        select_required(&local.runtime_versions, &remote.runtime_versions, &policy.mandatory_runtime);
    let schema_identities =
        select_required(&local.schema_identities, &remote.schema_identities, &policy.mandatory_schema_identity);
    let preserves_boundaries = select_required(
        &local.preserves_boundaries,
        &remote.preserves_boundaries,
        &policy.mandatory_preserves_boundary,
    );
    let is_downgrade = runtime_versions.is_empty() || schema_identities.is_empty() || preserves_boundaries.is_empty();
    let diagnostics = if is_downgrade && !policy.allow_security_downgrade {
        vec!["unsafe-downgrade".to_string()]
    } else {
        Vec::new()
    };
    let transports = intersection_all(&local.transports, &remote.transports);
    if transports.is_empty() {
        return Err(KernelError::invalid_harness("peer negotiation requires at least one common transport"));
    }
    debug_assert!(!transports.is_empty());
    debug_assert!(!is_downgrade || policy.allow_security_downgrade || !diagnostics.is_empty());
    Ok((
        FeatureVector {
            runtime_versions,
            registry_protocols: intersection_highest(&local.registry_protocols, &remote.registry_protocols),
            schema_identities,
            preserves_boundaries,
            handler_profiles: intersection_all(&local.handler_profiles, &remote.handler_profiles),
            transports,
            replay: local.replay && remote.replay,
        },
        diagnostics,
    ))
}

fn select_required(local: &[String], remote: &[String], required: &str) -> Vec<String> {
    if local.iter().any(|value| value == required) && remote.iter().any(|value| value == required) {
        vec![required.to_string()]
    } else {
        Vec::new()
    }
}

fn intersection_highest(left: &[String], right: &[String]) -> Vec<String> {
    let right = right.iter().collect::<alloc::collections::BTreeSet<_>>();
    left.iter().filter(|value| right.contains(value)).max().cloned().into_iter().collect()
}

fn intersection_all(left: &[String], right: &[String]) -> Vec<String> {
    let right = right.iter().collect::<alloc::collections::BTreeSet<_>>();
    let mut values = left.iter().filter(|value| right.contains(value)).cloned().collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

fn join_admitted(join: &JoinRequest, offers: &[CapabilityOffer]) -> bool {
    offers.iter().any(|offer| {
        offer.capability == join.required_capability
            && (offer.scope == join.target || offer.scope == "*")
            && offer.attenuation != "deny"
    })
}
