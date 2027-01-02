//! Lease sealing, quarantine capsule construction, migration receipt sealing, and BLAKE3 helpers.

pub(super) fn validate_epoch_and_owner(
    current: &super::types::ActorPlacementLease,
    node_id: &str,
    presented_epoch: u64,
) -> Result<(), super::fault::ClusterRouterError> {
    if presented_epoch != current.placement_epoch {
        return Err(super::fault::ClusterRouterError::StalePlacementEpoch {
            actor_id: current.actor_id.clone(),
            node_id: node_id.to_string(),
            presented_epoch,
            current_epoch: current.placement_epoch,
        });
    }
    if current.owner_node != node_id {
        return Err(super::fault::ClusterRouterError::NotLeaseOwner {
            actor_id: current.actor_id.clone(),
            presented_node: node_id.to_string(),
            actual_owner: current.owner_node.clone(),
        });
    }
    Ok(())
}

pub(super) struct LeaseSpec<'a> {
    pub(super) actor_id: &'a str,
    pub(super) owner_node: &'a str,
    pub(super) placement_epoch: u64,
    pub(super) granted_tick: u64,
    pub(super) lease_span_ticks: u64,
}

pub(super) fn build_lease(spec: LeaseSpec<'_>) -> super::types::ActorPlacementLease {
    let LeaseSpec {
        actor_id,
        owner_node,
        placement_epoch,
        granted_tick,
        lease_span_ticks,
    } = spec;
    let expires_at_tick = granted_tick.saturating_add(lease_span_ticks);
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"aspen.actor-placement-lease.v1\0");
    hasher.update(actor_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(owner_node.as_bytes());
    hasher.update(&placement_epoch.to_le_bytes());
    hasher.update(&granted_tick.to_le_bytes());
    hasher.update(&expires_at_tick.to_le_bytes());
    let fence_digest = format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(expires_at_tick >= granted_tick);
    debug_assert!(is_valid_blake3_ref(&fence_digest));
    super::types::ActorPlacementLease {
        actor_id: actor_id.to_string(),
        owner_node: owner_node.to_string(),
        placement_epoch,
        granted_tick,
        expires_at_tick,
        fence_digest,
    }
}

pub(super) struct QuarantineCapsuleInput<'a> {
    pub(super) actor_id: &'a str,
    pub(super) node_id: &'a str,
    pub(super) placement_epoch: u64,
    pub(super) failed_seq: u64,
    pub(super) lease_fence_digest: &'a str,
    pub(super) command_id: &'a str,
    pub(super) reason: super::types::QuarantineReason,
    pub(super) expected_state_ref: String,
    pub(super) actual_state_ref: String,
    pub(super) input_ref: String,
    pub(super) effect_request_ref: String,
    pub(super) effect_response_ref: String,
    pub(super) output_ref: String,
    pub(super) replayed_log_len: usize,
}

pub(super) fn build_quarantine_capsule(input: QuarantineCapsuleInput<'_>) -> super::types::QuarantineReplayCapsule {
    let policy_decision_ref = domain_ref("aspen.quarantine-policy.v1", &[
        input.actor_id.as_bytes(),
        input.node_id.as_bytes(),
        &input.placement_epoch.to_le_bytes(),
        input.reason.kind_str().as_bytes(),
    ]);
    let action_ref = domain_ref("aspen.quarantine-action.v1", &[
        input.actor_id.as_bytes(),
        &input.failed_seq.to_le_bytes(),
        input.command_id.as_bytes(),
        input.input_ref.as_bytes(),
    ]);
    let receipt_ref = domain_ref("aspen.quarantine-receipt.v1", &[
        input.lease_fence_digest.as_bytes(),
        &input.failed_seq.to_le_bytes(),
        input.effect_request_ref.as_bytes(),
        input.effect_response_ref.as_bytes(),
    ]);

    let mut capsule = super::types::QuarantineReplayCapsule {
        schema: super::types::QUARANTINE_CAPSULE_SCHEMA_V1.to_string(),
        capsule_ref: String::new(),
        actor_id: input.actor_id.to_string(),
        node_id: input.node_id.to_string(),
        placement_epoch: input.placement_epoch,
        failed_seq: input.failed_seq,
        reason: input.reason,
        expected_state_ref: input.expected_state_ref,
        actual_state_ref: input.actual_state_ref,
        input_ref: input.input_ref,
        effect_request_ref: input.effect_request_ref,
        effect_response_ref: input.effect_response_ref,
        policy_decision_ref,
        action_ref,
        receipt_ref,
        output_ref: input.output_ref,
        replayed_log_len: input.replayed_log_len,
    };
    let canonical = capsule.canonical_value();
    capsule.capsule_ref = molten_preserves_shell::canonical_hash(&canonical).unwrap_or_else(|_| {
        domain_ref("aspen.quarantine-capsule.v1", &[capsule.actor_id.as_bytes(), &capsule.failed_seq.to_le_bytes()])
    });
    debug_assert!(is_valid_blake3_ref(&capsule.capsule_ref));
    debug_assert!(!capsule.actor_id.is_empty());
    capsule
}

pub(super) fn domain_ref(domain: &str, parts: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    hasher.update(b"\0");
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

pub(super) fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

pub(super) struct MigrationReceiptInput<'a> {
    pub(super) actor_id: &'a str,
    pub(super) source_node: &'a str,
    pub(super) source_arch: super::types::NodeArch,
    pub(super) target_node: &'a str,
    pub(super) target_arch: super::types::NodeArch,
    pub(super) previous_epoch: u64,
    pub(super) new_epoch: u64,
    pub(super) snapshot: &'a super::wire::PortableActorSnapshotV1,
    pub(super) freeze_ticks: u64,
    pub(super) freeze_latency_micros: u64,
    pub(super) lease: super::types::ActorPlacementLease,
}

pub(super) fn build_migration_receipt(input: MigrationReceiptInput<'_>) -> super::types::CrossIsaMigrationReceiptV1 {
    let is_cross_isa = input.source_arch != input.target_arch;
    let preserved_idempotency_keys = input.snapshot.idempotency_keys.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"aspen.cross-isa-migration-receipt.v1\0");
    hash_len_prefixed(&mut hasher, super::types::CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1.as_bytes());
    hash_len_prefixed(&mut hasher, input.actor_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.source_node.as_bytes());
    hash_len_prefixed(&mut hasher, input.source_arch.as_str().as_bytes());
    hash_len_prefixed(&mut hasher, input.target_node.as_bytes());
    hash_len_prefixed(&mut hasher, input.target_arch.as_str().as_bytes());
    hasher.update(&input.previous_epoch.to_le_bytes());
    hasher.update(&input.new_epoch.to_le_bytes());
    hash_len_prefixed(&mut hasher, input.snapshot.module_blake3.as_bytes());
    hash_len_prefixed(&mut hasher, input.snapshot.snapshot_digest.as_bytes());
    hash_len_prefixed(&mut hasher, input.snapshot.linear_memory_blake3.as_bytes());
    hasher.update(&input.snapshot.linear_memory_pages.to_le_bytes());
    hasher.update(&input.snapshot.committed_seq.to_le_bytes());
    hasher.update(&(preserved_idempotency_keys as u64).to_le_bytes());
    hasher.update(&input.freeze_ticks.to_le_bytes());
    hasher.update(&input.freeze_latency_micros.to_le_bytes());
    hasher.update(&[u8::from(is_cross_isa)]);
    hash_len_prefixed(&mut hasher, input.lease.fence_digest.as_bytes());
    let receipt_digest = format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(is_valid_blake3_ref(&receipt_digest));
    debug_assert!(input.new_epoch > input.previous_epoch);

    super::types::CrossIsaMigrationReceiptV1 {
        schema: super::types::CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1.to_string(),
        actor_id: input.actor_id.to_string(),
        source_node: input.source_node.to_string(),
        source_arch: input.source_arch,
        target_node: input.target_node.to_string(),
        target_arch: input.target_arch,
        previous_epoch: input.previous_epoch,
        new_epoch: input.new_epoch,
        module_blake3: input.snapshot.module_blake3.clone(),
        snapshot_digest: input.snapshot.snapshot_digest.clone(),
        linear_memory_blake3: input.snapshot.linear_memory_blake3.clone(),
        linear_memory_pages: input.snapshot.linear_memory_pages,
        committed_seq: input.snapshot.committed_seq,
        preserved_idempotency_keys,
        freeze_ticks: input.freeze_ticks,
        freeze_latency_micros: input.freeze_latency_micros,
        is_cross_isa,
        lease: input.lease,
        receipt_digest,
    }
}

pub(super) fn blake3_ref(bytes: &[u8]) -> String {
    molten_preserves_shell::content_ref_from_bytes(bytes)
}

pub(super) fn is_valid_blake3_ref(digest: &str) -> bool {
    let Some(hex) = digest.strip_prefix("blake3:") else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
