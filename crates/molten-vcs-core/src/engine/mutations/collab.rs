//! Jujutsu operation-log and Radicle COB transition handlers for
//! [`crate::engine::RepositoryStateMachine`].

use alloc::string::ToString;

pub(in crate::engine) struct JjOpAppendInput {
    pub repo: alloc::string::String,
    pub op_id: crate::model::ContentDigest,
    pub parent_ops: alloc::vec::Vec<crate::model::ContentDigest>,
    pub view_digest: crate::model::ContentDigest,
    pub working_copy_commit: crate::model::ContentDigest,
    pub origin_node: alloc::string::String,
}

pub(in crate::engine) struct CobUpsertInput {
    pub repo: alloc::string::String,
    pub cob_type: alloc::string::String,
    pub object_id: alloc::string::String,
    pub actor_id: alloc::string::String,
    pub expected_epoch: u64,
    pub payload_digest: crate::model::ContentDigest,
    pub payload_json: alloc::string::String,
}

pub(in crate::engine) fn append_jj_op(
    machine: &mut crate::engine::RepositoryStateMachine,
    pos: crate::engine::LogPosition,
    input: JjOpAppendInput,
) -> Result<crate::engine::ApplyOutcome, crate::engine::StateError> {
    let JjOpAppendInput {
        repo,
        op_id,
        parent_ops,
        view_digest,
        working_copy_commit,
        origin_node,
    } = input;
    crate::model::validate_repo_name(&repo)?;
    crate::model::validate_identifier(crate::model::IdentifierKind("origin_node"), &origin_node)?;
    if parent_ops.contains(&op_id) {
        return Err(crate::engine::StateError::SelfParentJjOp { repo, op_id });
    }

    let log_state = machine.jj_ops.entry(repo.clone()).or_default();
    if let Some(existing) = log_state.operations.get(&op_id) {
        let has_same_digests = existing.parent_ops == parent_ops
            && existing.view_digest == view_digest
            && existing.working_copy_commit == working_copy_commit;
        if has_same_digests && existing.origin_node == origin_node {
            return Ok(crate::engine::ApplyOutcome::JjOpAppended {
                repo,
                op_id,
                op_heads: log_state.op_heads.clone(),
            });
        }
        return Err(crate::engine::StateError::ConflictingJjOpId { repo, op_id });
    }

    for parent in &parent_ops {
        log_state.referenced_as_parent.insert(parent.clone());
        log_state.op_heads.remove(parent);
    }
    if !log_state.referenced_as_parent.contains(&op_id) {
        log_state.op_heads.insert(op_id.clone());
    }

    machine.known_objects.insert(view_digest.clone());
    machine.known_objects.insert(working_copy_commit.clone());

    let op = crate::engine::JjOperation {
        repo: repo.clone(),
        op_id: op_id.clone(),
        parent_ops,
        view_digest,
        working_copy_commit,
        origin_node,
        log_index: pos.log_index,
        term: pos.term,
    };
    log_state.operations.insert(op_id.clone(), op);
    let op_heads = log_state.op_heads.clone();
    debug_assert!(log_state.operations.contains_key(&op_id));
    debug_assert!(!log_state.op_heads.is_empty());

    Ok(crate::engine::ApplyOutcome::JjOpAppended { repo, op_id, op_heads })
}

pub(in crate::engine) fn upsert_cob(
    machine: &mut crate::engine::RepositoryStateMachine,
    pos: crate::engine::LogPosition,
    input: CobUpsertInput,
) -> Result<crate::engine::ApplyOutcome, crate::engine::StateError> {
    let CobUpsertInput {
        repo,
        cob_type,
        object_id,
        actor_id,
        expected_epoch,
        payload_digest,
        payload_json,
    } = input;
    crate::model::validate_repo_name(&repo)?;
    crate::model::validate_identifier(crate::model::IdentifierKind("cob_type"), &cob_type)?;
    crate::model::validate_identifier(crate::model::IdentifierKind("object_id"), &object_id)?;
    crate::model::validate_identifier(crate::model::IdentifierKind("actor_id"), &actor_id)?;

    validate_cob_payload(&payload_json, &payload_digest)?;

    let key = (repo.clone(), cob_type.clone(), object_id.clone());
    let current_epoch = machine.cobs.get(&key).map_or(0, |rec| rec.epoch);
    if current_epoch != expected_epoch {
        return Err(crate::engine::StateError::CobEpochMismatch {
            repo,
            cob_type,
            object_id,
            expected: expected_epoch,
            actual: current_epoch,
        });
    }
    let new_epoch = current_epoch.checked_add(1).ok_or_else(|| crate::engine::StateError::ArithmeticOverflow {
        field: "cob_epoch".to_string(),
    })?;

    machine.known_objects.insert(payload_digest.clone());
    machine.cobs.insert(key.clone(), crate::engine::CobRecord {
        repo: repo.clone(),
        cob_type: cob_type.clone(),
        object_id: object_id.clone(),
        epoch: new_epoch,
        actor_id,
        payload_digest,
        payload_json,
        updated_log_index: pos.log_index,
        updated_term: pos.term,
    });
    debug_assert_eq!(new_epoch, expected_epoch.saturating_add(1));
    debug_assert!(machine.cobs.contains_key(&key));
    Ok(crate::engine::ApplyOutcome::CobUpserted {
        repo,
        cob_type,
        object_id,
        new_epoch,
    })
}

fn validate_cob_payload(
    payload_json: &str,
    payload_digest: &crate::model::ContentDigest,
) -> Result<(), crate::engine::StateError> {
    if payload_json.len() > crate::engine::MAX_COB_PAYLOAD_BYTES {
        return Err(crate::engine::StateError::Model(crate::model::ModelError::PayloadTooLarge {
            kind: "cob_payload_json".to_string(),
            actual: payload_json.len(),
            max: crate::engine::MAX_COB_PAYLOAD_BYTES,
        }));
    }
    let actual_digest = crate::model::ContentDigest::of_bytes(payload_json.as_bytes());
    if &actual_digest != payload_digest {
        return Err(crate::engine::StateError::CobPayloadDigestMismatch {
            expected: payload_digest.clone(),
            actual: actual_digest,
        });
    }
    let _: serde_json::Value = serde_json::from_str(payload_json).map_err(|err| {
        crate::engine::StateError::Model(crate::model::ModelError::Serialization {
            message: alloc::format!("invalid COB JSON payload: {err}"),
        })
    })?;
    debug_assert!(payload_json.len() <= crate::engine::MAX_COB_PAYLOAD_BYTES);
    debug_assert_eq!(&actual_digest, payload_digest);
    Ok(())
}
