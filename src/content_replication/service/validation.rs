use super::*;

pub(super) fn require_active(instance: &ServiceInstance) -> crate::failures::Result<()> {
    if instance.state != LifecycleState::Active {
        return Err(crate::failures::Failure::invalid_harness(
            "content-replication reconcile requires an active instance",
        ));
    }
    Ok(())
}

pub(super) fn validate_authority(
    manifest: &Manifest,
    observation: &AuthorityObservation,
) -> crate::failures::Result<()> {
    validate_ref(&observation.observation_ref, crate::codec::FieldLabel("replication authority observation"))?;
    let is_admitted_match = observation.admitted && observation.authority_ref == manifest.authority_ref;
    let is_service_match =
        observation.service_id == manifest.service_id && observation.generation == manifest.generation;
    if !is_admitted_match || !is_service_match {
        return Err(crate::failures::Failure::invalid_harness(
            "content-replication authority observation denied or drifted",
        ));
    }
    Ok(())
}

pub(super) fn validate_identity(manifest: &Manifest, observation: &IdentityObservation) -> crate::failures::Result<()> {
    validate_ref(&observation.observation_ref, crate::codec::FieldLabel("replication identity observation"))?;
    let is_current_match = observation.current && observation.identity_ref == manifest.identity_ref;
    let is_service_match =
        observation.service_id == manifest.service_id && observation.generation == manifest.generation;
    if !is_current_match || !is_service_match {
        return Err(crate::failures::Failure::invalid_harness(
            "content-replication identity observation is stale or mismatched",
        ));
    }
    Ok(())
}

// r[impl molten.content_replication.epoch_fencing]
pub(super) fn validate_membership(
    manifest: &Manifest,
    observation: &MembershipObservation,
) -> crate::failures::Result<()> {
    validate_ref(&observation.observation_ref, crate::codec::FieldLabel("replication membership observation"))?;
    if !observation.current || observation.membership_epoch != manifest.membership_epoch {
        return Err(crate::failures::Failure::invalid_harness("content-replication membership observation is stale"));
    }
    Ok(())
}

// r[impl molten.content_replication.epoch_fencing]
pub(super) fn validate_placement(
    manifest: &Manifest,
    observation: &PlacementObservation,
) -> crate::failures::Result<()> {
    validate_ref(&observation.observation_ref, crate::codec::FieldLabel("replication placement observation"))?;
    if !observation.current
        || observation.membership_epoch != manifest.membership_epoch
        || observation.placement_epoch != manifest.placement_epoch
    {
        return Err(crate::failures::Failure::invalid_harness("content-replication placement observation is stale"));
    }
    Ok(())
}

// r[impl molten.content_replication.resources_failures]
pub(super) fn validate_resources(
    manifest: &Manifest,
    plan: &Plan,
    observation: &ResourceObservation,
) -> crate::failures::Result<()> {
    validate_ref(&observation.reservation_ref, crate::codec::FieldLabel("replication resource reservation"))?;
    if !observation.admitted || observation.plan_ref != plan.plan_ref || observation.generation != manifest.generation {
        return Err(crate::failures::Failure::invalid_harness(
            "content-replication resource reservation denied or drifted",
        ));
    }
    Ok(())
}

// r[impl molten.content_replication.retention_confidentiality]
pub(super) fn validate_pin(
    manifest: &Manifest,
    action: &Action,
    observation: &PinObservation,
) -> crate::failures::Result<()> {
    validate_ref(&observation.pin_ref, crate::codec::FieldLabel("replication retention pin"))?;
    let is_admitted_op = observation.admitted && observation.operation_id == action.operation_id;
    let is_content_match =
        observation.content_ref == action.content_ref && observation.generation == manifest.generation;
    if !is_admitted_op || !is_content_match {
        return Err(crate::failures::Failure::invalid_harness("content-replication retention pin denied or drifted"));
    }
    Ok(())
}

// r[impl molten.content_replication.retention_confidentiality]
pub(super) fn validate_cleanup(
    manifest: &Manifest,
    action: &Action,
    observation: &CleanupObservation,
) -> crate::failures::Result<()> {
    validate_ref(&observation.cleanup_ref, crate::codec::FieldLabel("replication cleanup admission"))?;
    let is_admitted_op = observation.admitted && observation.operation_id == action.operation_id;
    let is_content_match =
        observation.content_ref == action.content_ref && observation.generation == manifest.generation;
    if !is_admitted_op || !is_content_match {
        return Err(crate::failures::Failure::invalid_harness(
            "content-replication cleanup admission denied or drifted",
        ));
    }
    Ok(())
}

// r[impl molten.content_replication.receiver_driven]
// r[impl molten.content_replication.epoch_fencing]
pub(super) fn validate_envelope(
    manifest: &Manifest,
    action: &Action,
    envelope: &TransferEnvelope,
) -> crate::failures::Result<()> {
    validate_ref(&envelope.transfer_ref, crate::codec::FieldLabel("replication transfer observation"))?;
    validate_ref(&envelope.transport_verification_ref, crate::codec::FieldLabel("replication transport verification"))?;
    let manifest_ref = manifest
        .contents
        .iter()
        .find(|content| content.content_ref == action.content_ref)
        .map(|content| content.manifest_ref.as_str());
    let is_operation_match = envelope.operation_id == action.operation_id
        && envelope.content_ref == action.content_ref
        && Some(envelope.manifest_ref.as_str()) == manifest_ref;
    let is_peers_match = envelope.source_peer.as_str() == action.source_peer.as_deref().unwrap_or("")
        && envelope.target_peer == action.target_peer;
    let is_epochs_match = envelope.generation == manifest.generation
        && envelope.membership_epoch == manifest.membership_epoch
        && envelope.placement_epoch == manifest.placement_epoch;
    let is_payload_match =
        envelope.encoded_bytes == action.encoded_bytes && envelope.protected == action.preserve_protected_form;
    let is_route_match = is_operation_match && is_peers_match;
    let is_state_match = is_epochs_match && is_payload_match;
    if !is_route_match || !is_state_match {
        return Err(crate::failures::Failure::invalid_harness(
            "content-replication transfer envelope is stale or mismatched",
        ));
    }
    debug_assert!(is_route_match);
    debug_assert!(is_state_match);
    Ok(())
}

// r[impl molten.content_replication.receiver_driven]
// r[impl molten.content_replication.epoch_fencing]
pub(super) fn validate_verification(
    manifest: &Manifest,
    action: &Action,
    observation: &VerificationObservation,
) -> crate::failures::Result<()> {
    validate_ref(&observation.verification_ref, crate::codec::FieldLabel("replication verification observation"))?;
    let replica = &observation.replica;
    let is_authorized = observation.identity_verified
        && observation.authorization_admitted
        && observation.operation_id == action.operation_id;
    let is_target_match = replica.content_ref == action.content_ref && replica.peer_id == action.target_peer;
    let is_epochs_match = replica.generation == manifest.generation
        && replica.membership_epoch == manifest.membership_epoch
        && replica.placement_epoch == manifest.placement_epoch;
    let is_replica_match =
        replica.present && replica.identity_verified && replica.protected == action.preserve_protected_form;
    let is_subject_match = is_authorized && is_target_match;
    let is_state_match = is_epochs_match && is_replica_match;
    if !is_subject_match || !is_state_match {
        return Err(crate::failures::Failure::invalid_harness(
            "content-replication verification is incomplete or stale",
        ));
    }
    debug_assert!(is_subject_match);
    debug_assert!(is_state_match);
    Ok(())
}

pub(super) fn validate_ref(reference: &str, field: crate::codec::FieldLabel<'_>) -> crate::failures::Result<()> {
    if !valid_ref(reference) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{} is not a canonical BLAKE3 reference",
            field.0
        )));
    }
    Ok(())
}
