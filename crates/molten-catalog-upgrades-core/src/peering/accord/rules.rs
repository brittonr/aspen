//! Bootstrap input, handshake, offer, and join validation.

use super::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn validate_bootstrap_input(input: &BootstrapInput) -> Result<()> {
    validate_non_empty(&input.kind, molten_preserves_core::view::FieldLabel("bootstrap input kind"))?;
    validate_non_empty(&input.peer, molten_preserves_core::view::FieldLabel("bootstrap input peer"))?;
    validate_endpoint(&input.endpoint_id)?;
    require_ref(&input.provenance_ref, molten_preserves_core::view::FieldLabel("bootstrap input provenance ref"))?;
    validate_refs(&input.policy_refs, "bootstrap input policy ref")
}

pub(super) fn validate_handshake_input(input: &HandshakeValueInput<'_>) -> Result<()> {
    validate_non_empty(input.node_id, molten_preserves_core::view::FieldLabel("peer handshake node id"))?;
    require_ref(input.identity_ref, molten_preserves_core::view::FieldLabel("peer handshake node identity ref"))?;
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
    validate_non_empty(&offer.capability, molten_preserves_core::view::FieldLabel("capability offer capability"))?;
    validate_non_empty(&offer.scope, molten_preserves_core::view::FieldLabel("capability offer scope"))?;
    validate_non_empty(&offer.attenuation, molten_preserves_core::view::FieldLabel("capability offer attenuation"))?;
    validate_refs(&offer.policy_refs, "capability offer policy ref")
}

pub(super) fn validate_join(join: &JoinRequest) -> Result<()> {
    validate_non_empty(&join.kind, molten_preserves_core::view::FieldLabel("join kind"))?;
    validate_non_empty(&join.target, molten_preserves_core::view::FieldLabel("join target"))?;
    validate_non_empty(&join.required_capability, molten_preserves_core::view::FieldLabel("join required capability"))
}

fn validate_endpoint(endpoint_id: &str) -> Result<()> {
    if endpoint_id.starts_with("iroh:") {
        return Ok(());
    }
    Err(KernelError::invalid_harness(format!(
        "expected iroh endpoint id for peer bootstrap, got {endpoint_id}"
    )))
}

pub(super) struct CountBound {
    pub(super) actual: usize,
    pub(super) maximum: usize,
}

/// `{label} count {actual} exceeds bound {maximum}`: the bootstrap shell's own bound message.
pub(super) fn ensure_at_most(bound: CountBound, label: &str) -> Result<()> {
    if bound.actual <= bound.maximum {
        return Ok(());
    }
    Err(KernelError::invalid_harness(format!(
        "{label} count {} exceeds bound {}",
        bound.actual, bound.maximum
    )))
}

fn validate_non_empty(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if value.trim().is_empty() {
        return Err(KernelError::invalid_harness(format!("{} must not be empty", field.as_str())));
    }
    Ok(())
}

fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    let field_label = molten_preserves_core::view::FieldLabel(field);
    refs.iter().try_for_each(|reference| require_ref(reference, field_label))
}

/// Admits a canonical content reference; the denial nests the reference check's shell rendering.
pub(super) fn require_ref(reference: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    crate::peering::wire::validate_ref(reference).map_err(|error| {
        KernelError::invalid_harness(format!(
            "expected canonical content ref for {}, got {reference}: {}",
            field.as_str(),
            error.failure_text()
        ))
    })
}
