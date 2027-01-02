use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const WORLD_OBJECT_MANIFEST_CONTEXT: &str = "onixresearch.molten.world-distribution.object-manifest.v1";

// r[impl molten.world_distribution.closure]
pub fn replica_mirroring_manifest(
    projection: &ReplicaDagProjection,
    profile: &ReplicaReplicationProfile,
) -> Result<crate::content_replication::Manifest, Vec<ReplicaMeshIssue>> {
    if projection.objects.is_empty() || projection.objects.len() > MAX_WORLD_DISTRIBUTION_OBJECTS {
        return Err(vec![ReplicaMeshIssue::ObjectLimitExceeded]);
    }
    if profile.max_transfer_bytes == 0 || profile.max_transfer_bytes > MAX_WORLD_DISTRIBUTION_BYTES {
        return Err(vec![ReplicaMeshIssue::InvalidBounds("replication-transfer-bytes")]);
    }
    let mut contents = projection
        .objects
        .iter()
        .map(|descriptor| {
            Ok(crate::content_replication::ReplicaRule {
                content_ref: descriptor.object_ref.as_str().to_string(),
                manifest_ref: object_manifest_ref(&projection.requested, descriptor)?,
                encoded_bytes: descriptor.encoded_bytes,
                protected: true,
                transform_ref: None,
                cleanup_authority_ref: None,
            })
        })
        .collect::<Result<Vec<_>, ReplicaMeshIssue>>()
        .map_err(|issue| vec![issue])?;
    contents.sort();
    let manifest = crate::content_replication::Manifest {
        service_id: profile.service_id.clone(),
        generation: profile.generation,
        membership_epoch: profile.membership_epoch,
        placement_epoch: profile.placement_epoch,
        authority_ref: profile.authority_ref.clone(),
        identity_ref: profile.identity_ref.clone(),
        content_profile_ref: profile.content_profile_ref.clone(),
        transport_profile_ref: profile.transport_profile_ref.clone(),
        retention_policy_ref: profile.retention_policy_ref.clone(),
        evidence_profile_ref: profile.evidence_profile_ref.clone(),
        ports: crate::content_replication::REQUIRED_PORTS.iter().map(ToString::to_string).collect(),
        policy: crate::content_replication::ReplicaPolicy {
            desired_replicas: profile.desired_replicas,
            minimum_verified_replicas: profile.minimum_verified_replicas,
            minimum_fault_domains: profile.minimum_fault_domains,
        },
        repair: crate::content_replication::RepairPolicy {
            max_attempts: profile.max_attempts,
            allow_handoff: false,
            cleanup_after_handoff: false,
        },
        resources: crate::content_replication::ResourceLimits {
            max_concurrent_transfers: profile.max_concurrent_transfers,
            max_transfer_bytes: profile.max_transfer_bytes,
            max_queue_depth: profile.max_queue_depth,
            max_timers: profile.max_timers,
            max_diagnostics: MAX_WORLD_DISTRIBUTION_DIAGNOSTICS,
        },
        contents,
        non_claims: crate::content_replication::NON_CLAIMS.iter().map(ToString::to_string).collect(),
    };
    let issues = crate::content_replication::validate_manifest(&manifest);
    if !issues.is_empty() {
        return Err(vec![ReplicaMeshIssue::ReplicationPlanningDenied(format!(
            "manifest:{issues:?}"
        ))]);
    }
    debug_assert_eq!(manifest.contents.len(), projection.objects.len());
    debug_assert!(manifest.resources.max_transfer_bytes <= MAX_WORLD_DISTRIBUTION_BYTES);
    Ok(manifest)
}

// r[impl molten.world_distribution.closure]
// r[impl molten.world_distribution.partial]
pub fn plan_replica_mirroring(
    projection: &ReplicaDagProjection,
    request: &ReplicaReplicationPlanRequest,
) -> Result<ReplicaReplicationPlan, Vec<ReplicaMeshIssue>> {
    let manifest = replica_mirroring_manifest(projection, &request.profile)?;
    validate_mirroring_inventory(projection, &manifest, &request.inventory)?;
    let shared_plan = crate::content_replication::plan(&crate::content_replication::ReconcileInput {
        manifest: manifest.clone(),
        inventory: request.inventory.clone(),
        peers: request.peers.clone(),
        history: request.history.clone(),
        observed_tick: request.observed_tick,
    })
    .map_err(|issue| vec![ReplicaMeshIssue::ReplicationPlanningDenied(format!("{issue:?}"))])?;
    let expected = projection
        .objects
        .iter()
        .map(|descriptor| descriptor.object_ref.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    let unsolicited = shared_plan.actions.iter().find(|action| !expected.contains(action.content_ref.as_str()));
    if let Some(action) = unsolicited {
        return Err(vec![ReplicaMeshIssue::ReplicationObjectUnsolicited(
            action.content_ref.clone(),
        )]);
    }
    debug_assert_eq!(manifest.contents.len(), expected.len());
    debug_assert!(shared_plan.actions.iter().all(|action| expected.contains(action.content_ref.as_str())));
    Ok(ReplicaReplicationPlan {
        closure_ref: projection.requested.clone(),
        manifest,
        shared_plan,
        activation_authorized: false,
        non_claims: mesh_non_claims(),
    })
}

fn validate_mirroring_inventory(
    projection: &ReplicaDagProjection,
    manifest: &crate::content_replication::Manifest,
    inventory: &crate::content_replication::Inventory,
) -> Result<(), Vec<ReplicaMeshIssue>> {
    let manifest_by_ref = manifest
        .contents
        .iter()
        .map(|content| (content.content_ref.as_str(), content))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    if manifest_by_ref.len() != projection.objects.len() {
        return Err(vec![ReplicaMeshIssue::ReplicationManifestDrift]);
    }
    let expected = projection
        .objects
        .iter()
        .map(|descriptor| descriptor.object_ref.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    let unknown = inventory.replicas.iter().find(|replica| !expected.contains(replica.content_ref.as_str()));
    if let Some(replica) = unknown {
        return Err(vec![ReplicaMeshIssue::ReplicationObjectUnsolicited(
            replica.content_ref.clone(),
        )]);
    }
    debug_assert_eq!(manifest_by_ref.len(), projection.objects.len());
    debug_assert!(inventory.replicas.iter().all(|replica| expected.contains(replica.content_ref.as_str())));
    Ok(())
}

fn object_manifest_ref(
    closure_ref: &crate::world_commit::WorldCommitRef,
    descriptor: &ReplicaObjectDescriptor,
) -> Result<String, ReplicaMeshIssue> {
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_OBJECT_MANIFEST_CONTEXT);
    update(&mut hasher, closure_ref.as_str())?;
    update(&mut hasher, descriptor.object_ref.as_str())?;
    update(&mut hasher, descriptor.domain.as_str())?;
    update(&mut hasher, descriptor.schema_ref.as_str())?;
    hasher.update(&descriptor.encoded_bytes.to_be_bytes());
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn update(hasher: &mut blake3::Hasher, value: &str) -> Result<(), ReplicaMeshIssue> {
    let len_bytes = u64::try_from(value.len()).map_err(|_| ReplicaMeshIssue::ByteLimitExceeded)?;
    hasher.update(&len_bytes.to_be_bytes());
    hasher.update(value.as_bytes());
    Ok(())
}
