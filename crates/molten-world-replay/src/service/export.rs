use molten_core::world_replay::*;

use super::super::*;
use super::support::*;

// r[impl molten.world_replay.capsule]
pub fn publish_playback_capsule(
    request: &PlaybackBlueprintRequest,
    payloads: &[PlaybackMemberPayload],
    exchange: &mut dyn WorldReplayExchangePort,
) -> molten_node_host::error::Result<super::model::PlaybackExportOutcome> {
    plan_playback(request).map_err(core_issues)?;
    let payloads = payload_map(payloads)?;
    if payloads.len() != request.capsule.members.len() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay export payload set does not match the capsule member set",
        ));
    }
    let capsule_record = canonical_playback_capsule(&request.capsule)?;
    let mut observations = Vec::with_capacity(request.capsule.members.len());
    for member in &request.capsule.members {
        let payload = payloads.get(member.object_ref.as_str()).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("world replay export payload is missing")
        })?;
        validate_payload_shape(member, payload, "export")?;
        let observation = exchange.export_member(member, payload)?;
        if observation.object_ref != member.object_ref {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "world replay exchange substituted the exported member identity",
            ));
        }
        molten_preserves_shell::require_content_ref_field(
            &observation.observation_ref,
            molten_preserves_shell::FieldLabel("world replay export observation"),
        )?;
        observations.push(observation);
    }
    debug_assert_eq!(observations.len(), request.capsule.members.len());
    debug_assert_eq!(capsule_record.kind, WORLD_REPLAY_CAPSULE_RECORD);
    Ok(super::model::PlaybackExportOutcome {
        capsule_record,
        observations,
    })
}

pub fn fetch_playback_capsule(
    request: &PlaybackBlueprintRequest,
    locator_hints: &std::collections::BTreeMap<String, String>,
    exchange: &mut dyn WorldReplayExchangePort,
) -> molten_node_host::error::Result<Vec<PlaybackMemberPayload>> {
    plan_playback(request).map_err(core_issues)?;
    if locator_hints.len() != request.capsule.members.len() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay locator set does not match the capsule member set",
        ));
    }
    let mut payloads = Vec::with_capacity(request.capsule.members.len());
    for member in &request.capsule.members {
        let locator_hint = locator_hints.get(&member.object_ref).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("world replay member locator is missing")
        })?;
        if locator_hint.is_empty() || locator_hint.len() > MAX_WORLD_REPLAY_TEXT_BYTES {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "world replay member locator is empty or overbound",
            ));
        }
        let payload = exchange.import_member(member, locator_hint)?;
        validate_payload_shape(member, &payload, "fetch")?;
        payloads.push(payload);
    }
    for object_ref in locator_hints.keys() {
        if !request.capsule.members.iter().any(|member| member.object_ref == *object_ref) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "world replay locator set contains an undeclared member",
            ));
        }
    }
    debug_assert_eq!(payloads.len(), request.capsule.members.len());
    debug_assert_eq!(locator_hints.len(), payloads.len());
    Ok(payloads)
}

fn validate_payload_shape(
    member: &PlaybackPodMember,
    payload: &PlaybackMemberPayload,
    operation: &str,
) -> molten_node_host::error::Result<()> {
    if payload.object_ref != member.object_ref || u64::try_from(payload.bytes.len()).ok() != Some(member.length_bytes) {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world replay {operation} returned a substituted or overbound member"
        )));
    }
    Ok(())
}
