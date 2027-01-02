//! Live peer bootstrap checks and transport-evidence caveats.

pub(in super::super) fn evaluate_live_peer_bootstrap(
    state_root: &crate::node_state::DirectoryRoot,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
    delivered_from: Option<&str>,
) -> crate::failures::Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(envelope.peer_bootstrap_refs.len().saturating_add(2));
    if let Some(transport_peer) = delivered_from
        && let Err(error) = super::super::listen::endpoints::validate_iroh_endpoint_id(transport_peer)
    {
        diagnostics.push(format!("node control live peer transport identity invalid: {error}"));
        return Ok(diagnostics);
    }
    let mut admitted_peer_ref = None;
    for peer_ref in envelope.peer_bootstrap_refs.iter() {
        match super::super::store::storage::read_ledger_artifact(state_root, peer_ref) {
            Ok(value) => match super::super::access::peering::parse_control_live_peer_admission(&value) {
                Ok(admission) => {
                    let admission_diagnostics =
                        live_peer_admission_diagnostics(state_root, envelope, &admission, delivered_from)?;
                    if admission_diagnostics.is_empty() {
                        admitted_peer_ref = Some(admission.admission_ref);
                        break;
                    }
                    diagnostics.extend(admission_diagnostics);
                }
                Err(error) => {
                    if let Some(diagnostic) =
                        transport_evidence_not_authority_diagnostic(&value, TransportEvidenceDiagnostic {
                            reference: peer_ref,
                            reference_label: "node control live peer bootstrap ref",
                            authority_label: "bootstrap authority",
                        })
                    {
                        diagnostics.push(diagnostic);
                    } else {
                        diagnostics.push(format!(
                            "node control live peer bootstrap ref {peer_ref} is not an admission: {error}"
                        ));
                    }
                }
            },
            Err(error) => diagnostics.push(format!("node control live peer bootstrap {peer_ref} not found: {error}")),
        }
    }
    if admitted_peer_ref.is_none() {
        diagnostics.push("node control live peer bootstrap missing admitted ticket".to_string());
    }
    debug_assert!(admitted_peer_ref.is_some() || !diagnostics.is_empty());
    debug_assert!(!envelope.envelope_ref.is_empty());
    Ok(diagnostics)
}

fn check_pinned_endpoint_binding(
    admission: &super::super::access::entitlements::ControlLivePeerAdmission,
    delivered_from: Option<&str>,
) -> Option<String> {
    let transport_peer = delivered_from?;
    match admission.pinned_endpoint_id() {
        Some(pinned) if pinned == transport_peer => None,
        Some(pinned) => Some(format!(
            "node control live peer admission {} pinned endpoint {pinned} does not match QUIC transport identity {transport_peer}",
            admission.admission_ref
        )),
        None => Some(format!(
            "node control live peer admission {} does not pin a QUIC iroh::EndpointId (rejecting unpinned transport identity {transport_peer})",
            admission.admission_ref
        )),
    }
}

fn check_admission_ticket_binding(
    state_root: &crate::node_state::DirectoryRoot,
    admission: &super::super::access::entitlements::ControlLivePeerAdmission,
) -> Option<String> {
    match super::super::store::storage::read_ledger_artifact(state_root, &admission.ticket_ref) {
        Ok(value) => match super::super::access::issuance::parse_control_live_ticket(&value) {
            Ok(ticket) => (ticket.node_id != admission.node_id || ticket.topic != admission.topic).then(|| {
                format!("node control live peer admission {} ticket binding mismatch", admission.admission_ref)
            }),
            Err(error) => Some(format!(
                "node control live peer admission {} ticket is not a live ticket: {error}",
                admission.admission_ref
            )),
        },
        Err(error) => Some(format!(
            "node control live peer admission {} ticket {} not found: {error}",
            admission.admission_ref, admission.ticket_ref
        )),
    }
}

fn live_peer_admission_diagnostics(
    state_root: &crate::node_state::DirectoryRoot,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
    admission: &super::super::access::entitlements::ControlLivePeerAdmission,
    delivered_from: Option<&str>,
) -> crate::failures::Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(10);
    if admission.decision != "pass" {
        diagnostics.push(format!(
            "node control live peer admission {} decision {}",
            admission.admission_ref, admission.decision
        ));
    }
    if admission.peer_id != envelope.from_peer {
        diagnostics.push(format!(
            "node control live peer admission {} peer {} does not match {}",
            admission.admission_ref, admission.peer_id, envelope.from_peer
        ));
    }
    if let Some(diagnostic) = check_pinned_endpoint_binding(admission, delivered_from) {
        diagnostics.push(diagnostic);
    }
    if admission.node_id != envelope.to_node {
        diagnostics.push(format!(
            "node control live peer admission {} node {} does not match {}",
            admission.admission_ref, admission.node_id, envelope.to_node
        ));
    }
    if admission.topic != envelope.topic {
        diagnostics.push(format!(
            "node control live peer admission {} topic {} does not match {}",
            admission.admission_ref, admission.topic, envelope.topic
        ));
    }
    if let Some(diagnostic) = check_admission_ticket_binding(state_root, admission) {
        diagnostics.push(diagnostic);
    }
    if admission.sequence > envelope.sequence {
        diagnostics.push(format!(
            "node control live peer admission {} is not valid until sequence {}",
            admission.admission_ref, admission.sequence
        ));
    }
    if let Some(expires_at) = admission.expires_at
        && expires_at < envelope.sequence
    {
        diagnostics.push(format!(
            "node control live peer admission {} expired at sequence {expires_at}",
            admission.admission_ref
        ));
    }
    debug_assert!(!admission.admission_ref.is_empty());
    debug_assert!(admission.decision == "pass" || !diagnostics.is_empty());
    Ok(diagnostics)
}

pub(in super::super) struct TransportEvidenceDiagnostic<'a> {
    pub(in super::super) reference: &'a str,
    pub(in super::super) reference_label: &'a str,
    pub(in super::super) authority_label: &'a str,
}

pub(in super::super) fn transport_evidence_not_authority_diagnostic(
    value: &preserves::IOValue,
    spec: TransportEvidenceDiagnostic<'_>,
) -> Option<String> {
    let kind = crate::journal::artifact_kind(value);
    is_transport_observation_kind(kind).then(|| {
        format!("{} {} is transport evidence, not {}", spec.reference_label, spec.reference, spec.authority_label)
    })
}

fn is_transport_observation_kind(kind: &str) -> bool {
    matches!(
        kind,
        "node-control-live-transport-receipt"
            | "node-control-live-listener-receipt"
            | "node-control-live-send-receipt"
            | "node-control-live-send-retry-receipt"
            | "node-control-live-send-duplicate-receipt"
    )
}
