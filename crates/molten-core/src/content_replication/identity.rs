use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const OPERATION_CONTEXT: &str = "onixresearch.molten.content-replication.operation.v1";
const ACTION_CONTEXT: &str = "onixresearch.molten.content-replication.action.v1";
const PLAN_CONTEXT: &str = "onixresearch.molten.content-replication.plan.v2";
const REPAIR_PLAN_CONTEXT: &str = "onixresearch.molten.content-replication.closure-repair-plan.v1";

pub struct OperationFrame<'a> {
    pub manifest: &'a Manifest,
    pub content: &'a ReplicaRule,
    pub source_peer: Option<&'a str>,
    pub target_peer: &'a str,
    pub kind: ActionKind,
    pub attempt: u32,
}

// r[impl molten.content_replication.epoch_fencing]
pub fn identify_operation(input: OperationFrame<'_>) -> Result<String, Issue> {
    let mut hasher = blake3::Hasher::new_derive_key(OPERATION_CONTEXT);
    update(&mut hasher, &input.manifest.service_id)?;
    update(&mut hasher, &input.manifest.generation.to_string())?;
    update(&mut hasher, &input.manifest.membership_epoch.to_string())?;
    update(&mut hasher, &input.manifest.placement_epoch.to_string())?;
    update(&mut hasher, &input.content.content_ref)?;
    update(&mut hasher, &input.content.manifest_ref)?;
    update(&mut hasher, &input.content.encoded_bytes.to_string())?;
    update(
        &mut hasher,
        if input.content.protected {
            "protected"
        } else {
            "ordinary"
        },
    )?;
    update(&mut hasher, input.content.transform_ref.as_deref().unwrap_or("identity"))?;
    update(&mut hasher, input.source_peer.unwrap_or("receiver-source-selection-pending"))?;
    update(&mut hasher, input.target_peer)?;
    update(&mut hasher, input.kind.as_str())?;
    update(&mut hasher, &input.attempt.to_string())?;
    let digest = format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(crate::fabric::valid_blake3_ref(&digest));
    debug_assert_ne!(digest, input.content.content_ref);
    Ok(digest)
}

/// The identity of a closure repair plan.
///
/// The identity binds the required closure, the chosen donors, and the
/// completeness decision, so a plan whose completeness differs compares as a
/// different plan.
pub fn identify_repair_plan(
    required_objects: &[String],
    transfers: &[super::repair::ClosureTransfer],
    completeness: &super::repair::Completeness,
) -> Result<String, Issue> {
    let mut hasher = blake3::Hasher::new_derive_key(REPAIR_PLAN_CONTEXT);
    update(&mut hasher, &required_objects.join(","))?;
    update(&mut hasher, &transfers.len().to_string())?;
    for transfer in transfers {
        update(&mut hasher, &transfer.object_ref)?;
        update(&mut hasher, &transfer.donor_fault_domain)?;
        update(&mut hasher, &transfer.donor_peer_id)?;
    }
    update(&mut hasher, completeness.as_str())?;
    if let super::repair::Completeness::Incomplete { unrecoverable } = completeness {
        update(&mut hasher, &unrecoverable.join(","))?;
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

pub fn identify_action(operation_id: &str, kind: ActionKind) -> Result<String, Issue> {
    let mut hasher = blake3::Hasher::new_derive_key(ACTION_CONTEXT);
    update(&mut hasher, operation_id)?;
    update(&mut hasher, kind.as_str())?;
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

// r[impl molten.content_replication.planner]
pub fn identify_plan(
    manifest: &Manifest,
    observed_tick: u64,
    actions: &[Action],
    replica_deficits: &[ReplicaDeficit],
) -> Result<String, Issue> {
    let mut hasher = blake3::Hasher::new_derive_key(PLAN_CONTEXT);
    update(&mut hasher, &manifest.service_id)?;
    update(&mut hasher, &manifest.generation.to_string())?;
    update(&mut hasher, &manifest.membership_epoch.to_string())?;
    update(&mut hasher, &manifest.placement_epoch.to_string())?;
    update(&mut hasher, &observed_tick.to_string())?;
    update(&mut hasher, &actions.len().to_string())?;
    let mut number = String::new();
    for action in actions {
        update(&mut hasher, &action.action_id)?;
        update(&mut hasher, &action.operation_id)?;
        update(&mut hasher, action.kind.as_str())?;
        number.clear();
        core::fmt::write(&mut number, format_args!("{}", action.attempt)).map_err(|_| Issue::InvalidReference)?;
        update(&mut hasher, &number)?;
        update(&mut hasher, &action.content_ref)?;
        update(&mut hasher, action.source_peer.as_deref().unwrap_or("none"))?;
        update(&mut hasher, &action.target_peer)?;
    }
    update(&mut hasher, &replica_deficits.len().to_string())?;
    for deficit in replica_deficits {
        update(&mut hasher, &deficit.content_ref)?;
        number.clear();
        core::fmt::write(&mut number, format_args!("{}", deficit.missing_replicas))
            .map_err(|_| Issue::InvalidReference)?;
        update(&mut hasher, &number)?;
    }
    let digest = format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(crate::fabric::valid_blake3_ref(&digest));
    debug_assert_ne!(digest, manifest.service_id);
    Ok(digest)
}

fn update(hasher: &mut blake3::Hasher, value: &str) -> Result<(), Issue> {
    crate::shared::hash_be_len_prefixed_text(hasher, value).ok_or(Issue::InvalidReference)
}
