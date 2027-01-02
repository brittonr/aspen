pub(super) fn check_selection(
    input: &super::super::bundle::DynamicInput,
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    run_id: &str,
    summary: &super::super::content_model::DynamicRunSummary,
    selection: &super::super::content_model::DynamicRunSelection,
) -> Result<(), super::super::issue::DynamicIssue> {
    if selection.schema != super::super::classes::DYNAMIC_SELECTION_SCHEMA
        || selection.profile_version != super::super::classes::DYNAMIC_PROFILE_VERSION
    {
        return Err(super::super::issue::DynamicIssue::Selection);
    }
    if selection.run_id != run_id {
        return Err(super::super::issue::DynamicIssue::RunIdentity);
    }
    if selection.environment != input.environment {
        return Err(super::super::issue::DynamicIssue::RunEnvironment);
    }
    if selection.source_binding_ref != input.binding_ref {
        return Err(super::super::issue::DynamicIssue::RunBinding);
    }
    if selection.aspen_rev != input.aspen_rev || selection.run_kind != summary.run_kind {
        return Err(super::super::issue::DynamicIssue::Selection);
    }
    super::content::check_rail_and_backend(declaration, super::content::TransportIdentity {
        rail: &selection.execution_rail,
        backend: &selection.network_backend,
    })?;
    if let Some(ref supplied_key) = selection.controller_client_public_key
        && supplied_key != &declaration.topology.controller_client_public_key
    {
        return Err(super::super::issue::DynamicIssue::SelfSuppliedKeyRejected);
    }
    for host in &selection.hosts {
        if super::layout::is_loopback_endpoint(&host.endpoint) {
            return Err(super::super::issue::DynamicIssue::LoopbackPathDenied);
        }
        if let Some(ref supplied_probe) = host.probe_public_key {
            let declared = declaration.hosts.iter().find(|h| h.node_id == host.node_id);
            if declared.is_none_or(|d| d.probe_public_key != *supplied_probe) {
                return Err(super::super::issue::DynamicIssue::SelfSuppliedKeyRejected);
            }
        }
    }
    let selected: std::collections::BTreeSet<(&str, &str, &str)> = selection
        .hosts
        .iter()
        .map(|h| (h.node_id.as_str(), h.endpoint.as_str(), h.fault_domain.as_str()))
        .collect();
    let declared_endpoints: Vec<(String, String, String)> = declaration
        .hosts
        .iter()
        .map(|h| (h.node_id.clone(), h.endpoint(), h.fault_domain.clone()))
        .collect();
    let declared: std::collections::BTreeSet<(&str, &str, &str)> =
        declared_endpoints.iter().map(|(n, e, f)| (n.as_str(), e.as_str(), f.as_str())).collect();
    if selected != declared {
        return Err(super::super::issue::DynamicIssue::Cohort);
    }
    debug_assert_eq!(selected.len(), declared.len());
    debug_assert_eq!(selection.run_id, run_id);
    Ok(())
}

pub(super) fn authenticate_member_readiness(
    input: &super::super::bundle::DynamicInput,
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    artifacts: &mut super::content::ListedArtifacts<'_, '_>,
) -> Result<(), super::super::issue::DynamicIssue> {
    for host in &declaration.hosts {
        let filename = format!("readiness/{}.json", host.member);
        let bytes = artifacts.file(&filename)?.ok_or(super::super::issue::DynamicIssue::ReadinessSignature)?;
        let proof: super::super::content_model::DynamicMemberReadiness =
            serde_json::from_slice(&bytes).map_err(|_| super::super::issue::DynamicIssue::ContentMalformed)?;
        if super::layout::is_loopback_endpoint(&proof.endpoint) {
            return Err(super::super::issue::DynamicIssue::LoopbackPathDenied);
        }
        if proof.source_binding_ref != input.binding_ref {
            return Err(super::super::issue::DynamicIssue::RunBinding);
        }
        let expected_endpoint = host.endpoint();
        if proof.node_id != host.node_id || proof.endpoint != expected_endpoint {
            return Err(super::super::issue::DynamicIssue::Cohort);
        }
        let challenge = crate::live_reliability::authority::Challenge {
            nonce: proof.signed_probe.challenge.nonce,
            node_id: host.node_id.clone(),
            endpoint: expected_endpoint,
            source_binding_ref: input.binding_ref.clone(),
            startup_ref: proof.startup_ref.clone(),
            health_ref: proof.health_ref.clone(),
        };
        crate::live_reliability::authority::verify_peer_probe(&host.probe_public_key, &proof.signed_probe, &challenge)
            .map_err(|_| super::super::issue::DynamicIssue::ReadinessSignature)?;
    }
    debug_assert!(!declaration.hosts.is_empty());
    debug_assert!(!input.binding_ref.is_empty());
    Ok(())
}

pub(super) fn authenticate_controller_action(
    input: &super::super::bundle::DynamicInput,
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    run_id: &str,
    run_kind: super::super::classes::DynamicRunKind,
    artifacts: &mut super::content::ListedArtifacts<'_, '_>,
) -> Result<(), super::super::issue::DynamicIssue> {
    let bytes = artifacts
        .file(super::super::content_model::CONTROLLER_ACTION_FILE)?
        .ok_or(super::super::issue::DynamicIssue::ControllerSignature)?;
    let action: super::super::content_model::DynamicControllerAction =
        serde_json::from_slice(&bytes).map_err(|_| super::super::issue::DynamicIssue::ContentMalformed)?;
    let is_run_match = action.payload.run_id == run_id && action.payload.environment == input.environment;
    let is_binding_match =
        action.payload.source_binding_ref == input.binding_ref && action.payload.run_kind == run_kind;
    if !is_run_match || !is_binding_match {
        return Err(super::super::issue::DynamicIssue::ControllerSignature);
    }
    crate::live_reliability::authority::verify_invocation(
        &declaration.topology.controller_client_public_key,
        &action.payload,
        &action.authorization,
    )
    .map_err(|_| super::super::issue::DynamicIssue::ControllerSignature)
}
