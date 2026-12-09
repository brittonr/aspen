//! Bootstrap input, handshake, offer, and join validation.

use molten_preserves_core::bounded::VecSink;

use super::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn validate_bootstrap_input(input: &BootstrapInput) -> Result<()> {
    validate_non_empty(&input.kind, "bootstrap input kind")?;
    validate_non_empty(&input.peer, "bootstrap input peer")?;
    validate_endpoint(&input.endpoint_id)?;
    require_ref(&input.provenance_ref, "bootstrap input provenance ref")?;
    validate_refs(&input.policy_refs, "bootstrap input policy ref")
}

pub(super) fn validate_handshake_input(input: &HandshakeValueInput<'_>) -> Result<()> {
    validate_non_empty(input.node_id, "peer handshake node id")?;
    require_ref(input.identity_ref, "peer handshake node identity ref")?;
    validate_endpoint(input.endpoint_id)?;
    validate_features(input.features)?;
    validate_refs(input.policy_refs, "peer handshake policy ref")?;
    validate_refs(input.receipt_refs, "peer handshake receipt ref")?;
    input.requested_joins.iter().try_for_each(validate_join)?;
    input.capability_offers.iter().try_for_each(validate_offer)
}

fn validate_features(features: &FeatureVector) -> Result<()> {
    let required = [
        &features.runtime_versions,
        &features.registry_protocols,
        &features.schema_identities,
        &features.preserves_boundaries,
        &features.transports,
    ];
    if required.iter().any(|set| set.is_empty()) {
        return Err(KernelError::invalid_harness("peer feature vectors must include required feature sets"));
    }
    Ok(())
}

pub(super) fn validate_offer(offer: &CapabilityOffer) -> Result<()> {
    validate_non_empty(&offer.capability, "capability offer capability")?;
    validate_non_empty(&offer.scope, "capability offer scope")?;
    validate_non_empty(&offer.attenuation, "capability offer attenuation")?;
    validate_refs(&offer.policy_refs, "capability offer policy ref")
}

pub(super) fn validate_join(join: &JoinRequest) -> Result<()> {
    validate_non_empty(&join.kind, "join kind")?;
    validate_non_empty(&join.target, "join target")?;
    validate_non_empty(&join.required_capability, "join required capability")
}

fn validate_endpoint(endpoint_id: &str) -> Result<()> {
    if endpoint_id.starts_with("iroh:") {
        return Ok(());
    }
    Err(KernelError::invalid_harness(format!(
        "expected iroh endpoint id for peer bootstrap, got {endpoint_id}"
    )))
}

/// `{label} count {actual} exceeds bound {maximum}`: the bootstrap shell's own bound message.
pub(super) fn ensure_at_most(actual: usize, maximum: usize, label: &str) -> Result<()> {
    if actual <= maximum {
        return Ok(());
    }
    Err(KernelError::invalid_harness(format!("{label} count {actual} exceeds bound {maximum}")))
}

pub(super) fn push_bounded<T>(values: &mut impl VecSink<T>, value: T, maximum: usize, label: &str) -> Result<()> {
    let total = values
        .item_count()
        .checked_add(1)
        .ok_or_else(|| KernelError::invalid_harness(format!("{label} count overflow")))?;
    ensure_at_most(total, maximum, label)?;
    values.push_item(value);
    Ok(())
}

fn validate_non_empty(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(KernelError::invalid_harness(format!("{field} must not be empty")));
    }
    Ok(())
}

fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    refs.iter().try_for_each(|reference| require_ref(reference, field))
}

/// Admits a canonical content reference; the denial nests the reference check's shell rendering.
pub(super) fn require_ref(reference: &str, field: &str) -> Result<()> {
    crate::peering::wire::validate_ref(reference).map_err(|error| {
        KernelError::invalid_harness(format!(
            "expected canonical content ref for {field}, got {reference}: {}",
            error.failure_text()
        ))
    })
}
