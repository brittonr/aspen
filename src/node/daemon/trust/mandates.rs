//! Authority delegation checks for ingress envelopes.

/// Read-only in-memory authority delegation check (performs ZERO disk writes).
pub(in super::super) fn check_live_authority_delegation(
    root: &crate::node_state::DirectoryRoot,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
    delivered_from: Option<&str>,
) -> crate::failures::Result<(Option<String>, Vec<String>)> {
    let mut diagnostics = Vec::with_capacity(envelope.authority_refs.len().saturating_add(2));
    if let Some(transport_peer) = delivered_from
        && let Err(error) = super::super::listen::endpoints::validate_iroh_endpoint_id(transport_peer)
    {
        diagnostics.push(format!("node control live authority transport identity invalid: {error}"));
        return Ok((None, diagnostics));
    }
    let mut admitted_grant_ref = None;
    let candidate_authority_refs = envelope
        .authority_refs
        .iter()
        .filter(|authority_ref| envelope.request.authority_refs.contains(*authority_ref))
        .collect::<Vec<_>>();
    if candidate_authority_refs.is_empty() {
        diagnostics.push("node control live authority refs are not bound to the request".to_string());
    }
    for authority_ref in candidate_authority_refs {
        match super::super::store::storage::read_ledger_artifact(root, authority_ref) {
            Ok(value) => match super::super::access::issuance::parse_control_authority_grant(&value) {
                Ok(grant) => {
                    let mut grant_diagnostics = authority_grant_diagnostics(envelope, &grant);
                    if let Some(transport_peer) = delivered_from
                        && grant.peer_id.starts_with("iroh:")
                        && grant.peer_id != transport_peer
                    {
                        grant_diagnostics.push(format!(
                            "node control authority grant {} endpoint {} does not match QUIC transport identity {transport_peer}",
                            grant.grant_ref, grant.peer_id
                        ));
                    }
                    if grant_diagnostics.is_empty() {
                        admitted_grant_ref = Some(grant.grant_ref);
                        break;
                    }
                    diagnostics.extend(grant_diagnostics);
                }
                Err(error) => {
                    if let Some(diagnostic) =
                        super::super::trust::newcomers::transport_evidence_not_authority_diagnostic(
                            &value,
                            super::super::trust::newcomers::TransportEvidenceDiagnostic {
                                reference: authority_ref,
                                reference_label: "node control authority ref",
                                authority_label: "authority",
                            },
                        )
                    {
                        diagnostics.push(diagnostic);
                    } else {
                        diagnostics.push(format!("node control authority ref {authority_ref} is not a grant: {error}"));
                    }
                }
            },
            Err(error) => diagnostics.push(format!("node control authority grant {authority_ref} not found: {error}")),
        }
    }
    if admitted_grant_ref.is_none() {
        diagnostics.push("node control live authority delegation missing admitted grant".to_string());
    }
    debug_assert!(admitted_grant_ref.is_some() || !diagnostics.is_empty());
    debug_assert!(!envelope.envelope_ref.is_empty());
    Ok((admitted_grant_ref, diagnostics))
}

pub(in super::super) fn evaluate_live_authority_delegation(
    root: &crate::node_state::DirectoryRoot,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
    delivered_from: Option<&str>,
) -> crate::failures::Result<Vec<String>> {
    let (admitted_grant_ref, mut diagnostics) = check_live_authority_delegation(root, envelope, delivered_from)?;
    let decision = if admitted_grant_ref.is_some() { "pass" } else { "deny" };
    let receipt_value =
        super::super::stamping::stamps::receipt_value(&super::super::stamping::stamps::AuthorityReceiptValueInput {
            decision,
            envelope,
            grant_ref: admitted_grant_ref.as_deref(),
            diagnostics: &diagnostics,
        })?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::paths::control_authority_receipt_path(&envelope.envelope_ref)?,
        &receipt_value,
    )?;
    super::super::store::storage::import_artifact(root, &receipt_value)?;
    if decision == "deny" {
        diagnostics.push(format!("node control authority receipt {receipt_ref} denied"));
    }
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", admitted_grant_ref.is_some());
    Ok(diagnostics)
}

pub(in super::super) fn authority_grant_diagnostics(
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
    grant: &super::super::access::entitlements::ControlAuthorityGrant,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(8);
    if grant.peer_id != envelope.from_peer {
        diagnostics.push(format!(
            "node control authority grant {} peer {} does not match {}",
            grant.grant_ref, grant.peer_id, envelope.from_peer
        ));
    }
    if grant.node_id != envelope.to_node {
        diagnostics.push(format!(
            "node control authority grant {} node {} does not match {}",
            grant.grant_ref, grant.node_id, envelope.to_node
        ));
    }
    if !grant
        .operations
        .iter()
        .any(|operation| operation == "*" || operation == &envelope.request.operation)
    {
        diagnostics.push(format!(
            "node control authority grant {} does not allow operation {}",
            grant.grant_ref, envelope.request.operation
        ));
    }
    if grant.epoch > envelope.sequence {
        diagnostics
            .push(format!("node control authority grant {} is not valid until epoch {}", grant.grant_ref, grant.epoch));
    }
    if let Some(expires_at) = grant.expires_at
        && expires_at < envelope.sequence
    {
        diagnostics.push(format!("node control authority grant {} expired at epoch {expires_at}", grant.grant_ref));
    }
    if !grant.revocation_refs.is_empty() {
        diagnostics.push(format!("node control authority grant {} has revocation refs", grant.grant_ref));
    }
    if !scope_matches_request(
        &grant.target_scope,
        envelope.request.target_ref.as_deref(),
        envelope.request.payload_ref.as_deref(),
    ) {
        diagnostics.push(format!(
            "node control authority grant {} target scope {} does not match request",
            grant.grant_ref, grant.target_scope
        ));
    }
    if !scope_matches_refs(&grant.resource_scope, &envelope.resource_refs, &envelope.request.resource_refs) {
        diagnostics.push(format!(
            "node control authority grant {} resource scope {} does not match request",
            grant.grant_ref, grant.resource_scope
        ));
    }
    debug_assert!(!grant.grant_ref.is_empty());
    debug_assert!(grant.revocation_refs.is_empty() || !diagnostics.is_empty());
    diagnostics
}

fn scope_matches_request(scope: &str, target_ref: Option<&str>, payload_ref: Option<&str>) -> bool {
    scope == "*" || target_ref == Some(scope) || payload_ref == Some(scope)
}

fn scope_matches_refs(scope: &str, envelope_refs: &[String], request_refs: &[String]) -> bool {
    scope == "*"
        || envelope_refs.iter().any(|reference| reference == scope)
        || request_refs.iter().any(|reference| reference == scope)
}

pub(in super::super) fn ingress_idempotency_evidence_refs(
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> Vec<String> {
    let mut refs = Vec::with_capacity(
        envelope
            .peer_bootstrap_refs
            .len()
            .saturating_add(envelope.authority_refs.len())
            .saturating_add(envelope.resource_refs.len())
            .saturating_add(envelope.evidence_refs.len()),
    );
    refs.extend(envelope.peer_bootstrap_refs.iter().cloned());
    refs.extend(envelope.authority_refs.iter().cloned());
    refs.extend(envelope.resource_refs.iter().cloned());
    refs.extend(envelope.evidence_refs.iter().cloned());
    refs.sort();
    refs.dedup();
    refs
}
