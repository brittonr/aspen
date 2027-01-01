use molten_core::world_replay::*;

use super::super::*;

pub(super) fn payload_map(
    payloads: &[WorldReplayMemberPayload],
) -> molten_node_host::error::Result<std::collections::BTreeMap<&str, &WorldReplayMemberPayload>> {
    let mut map = std::collections::BTreeMap::new();
    for payload in payloads {
        if map.insert(payload.object_ref.as_str(), payload).is_some() {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "world replay payload set contains a duplicate member",
            ));
        }
    }
    Ok(map)
}

pub(super) fn validate_dependency_refs(dependency_refs: &[String]) -> molten_node_host::error::Result<()> {
    if dependency_refs.len() > MAX_WORLD_REPLAY_DEPENDENCY_REFS {
        return Err(molten_node_host::error::Failure::invalid_harness("world replay dependency refs exceed the bound"));
    }
    for reference in dependency_refs {
        validate_ref(reference, "world replay dependency")?;
    }
    Ok(())
}

pub(super) fn publish_exact(
    port: &mut dyn WorldReplayReceiptPort,
    record: &CanonicalWorldReplayRecord,
) -> molten_node_host::error::Result<()> {
    let published_ref = port.publish(record)?;
    if published_ref != record.record_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay receipt publication substituted the canonical record identity",
        ));
    }
    Ok(())
}

pub(super) fn validate_ref(reference: &str, field_name: &str) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::require_content_ref_field(reference, field_name)
}

pub(super) fn core_issues(issues: Vec<WorldReplayIssue>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world replay denied: {issues:?}"))
}

pub(super) fn placeholder_ref() -> String {
    const ZERO_DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    format!("blake3:{ZERO_DIGEST}")
}

/// The boundary facts the receipt states for the admitted observation boundary.
// r[impl molten.world_replay_boundary.claims]
pub(super) fn boundary_summary(
    request: &WorldReplayPlanRequest,
    effect_attempts: u32,
) -> molten_node_host::error::Result<ReplayBoundarySummary> {
    let admission = admit_replay_observations(&request.boundary, &request.trace).map_err(|blockers| {
        molten_node_host::error::Failure::invalid_harness(format!(
            "world replay observation boundary is blocked: {blockers:?}"
        ))
    })?;
    summarize_replay_boundary(&admission, &request.boundary, &request.trace.profile, effect_attempts).map_err(
        |blocker| {
            molten_node_host::error::Failure::invalid_harness(format!(
                "world replay boundary summary failed: {blocker:?}"
            ))
        },
    )
}
