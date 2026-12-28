//! Canonical BLAKE3 state digest computation for [`VaultStateMachine`].

use super::VaultStateMachine;

const SNAPSHOT_DIGEST_DOMAIN: &[u8] = b"aspen.vault.state-machine-digest.v1\0";

impl VaultStateMachine {
    /// Compute a canonical, deterministic 64-character lowercase hex BLAKE3 digest over the entire
    /// replicated state machine. Two replicas applying the same Raft log produce identical digests.
    #[must_use]
    pub fn canonical_digest_hex(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(SNAPSHOT_DIGEST_DOMAIN);
        hash_u64(&mut hasher, self.last_applied_index);
        hash_u64(&mut hasher, self.last_applied_term);
        hash_u64(&mut hasher, self.kek_epoch);
        hash_opt_str(&mut hasher, self.kek_commitment_blake3.as_deref());
        hasher.update(&[u8::from(self.mandatory_kek_rotation_required)]);
        hasher.update(&[self.custody_policy.threshold]);
        hash_u64(&mut hasher, self.custody_policy.custodians.len() as u64);
        for custodian in &self.custody_policy.custodians {
            hash_str(&mut hasher, custodian);
        }
        self.hash_custodian_shares(&mut hasher);
        self.hash_revocations(&mut hasher);
        self.hash_break_glass_receipts(&mut hasher);
        self.hash_catalog(&mut hasher);
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }

    fn hash_custodian_shares(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.custodian_shares.len() as u64);
        for (custodian, share) in &self.custodian_shares {
            hash_str(hasher, custodian);
            hasher.update(&[share.share_index]);
            hash_u64(hasher, share.kek_epoch);
            hash_str(hasher, &share.commitment_blake3);
            hash_str(hasher, &share.registered_by);
            hash_u64(hasher, share.registered_ms);
        }
    }

    fn hash_revocations(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.revoked_principals.len() as u64);
        for (key, rev) in &self.revoked_principals {
            hash_str(hasher, key);
            hash_opt_str(hasher, rev.grant_id.as_deref());
            hash_str(hasher, &rev.actor);
            hash_str(hasher, &rev.reason);
            hash_u64(hasher, rev.revoked_ms);
            hash_u64(hasher, rev.revoked_at_index);
            hash_u64(hasher, rev.revoked_at_term);
        }
        hash_u64(hasher, self.revoked_grants.len() as u64);
        for (key, rev) in &self.revoked_grants {
            hash_str(hasher, key);
            hash_str(hasher, &rev.principal);
            hash_str(hasher, &rev.actor);
            hash_str(hasher, &rev.reason);
            hash_u64(hasher, rev.revoked_ms);
            hash_u64(hasher, rev.revoked_at_index);
            hash_u64(hasher, rev.revoked_at_term);
        }
    }

    fn hash_break_glass_receipts(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.break_glass_receipts.len() as u64);
        for receipt in &self.break_glass_receipts {
            hash_str(hasher, &receipt.schema);
            hash_str(hasher, &receipt.receipt_id);
            hash_u64(hasher, receipt.custodian_shares.len() as u64);
            for share in &receipt.custodian_shares {
                hash_str(hasher, &share.custodian_id);
                hasher.update(&[share.share_index]);
                hash_str(hasher, &share.commitment_blake3);
            }
            hash_str(hasher, &receipt.actor);
            hash_str(hasher, &receipt.reason);
            hash_str(hasher, &receipt.recovered_kek_commitment_blake3);
            hash_u64(hasher, receipt.recovered_ms);
            hasher.update(&[u8::from(receipt.mandatory_kek_rotation_required)]);
        }
    }

    fn hash_catalog(&self, hasher: &mut blake3::Hasher) {
        hash_u64(hasher, self.catalog.rv());
        hash_u64(hasher, self.catalog.next_audit_seq());
        hash_u64(hasher, self.catalog.entries_map().len() as u64);
        for (key, record) in self.catalog.entries_map() {
            hash_str(hasher, key);
            hash_u64(hasher, record.created_ms);
            hash_u64(hasher, record.envelope.version);
            hash_u64(hasher, record.envelope.created_ms);
            hash_str(hasher, &record.envelope.algorithm);
            hash_bytes(hasher, &record.envelope.nonce);
            hash_bytes(hasher, &record.envelope.dek_nonce);
            hash_bytes(hasher, &record.envelope.wrapped_dek);
            hash_bytes(hasher, &record.envelope.ciphertext);
            hash_str(hasher, &record.envelope.ciphertext_blake3);
            hash_str(hasher, &record.envelope.aad_blake3);
            hash_str(hasher, &record.updated_by);
            hash_u64(hasher, record.updated_ms);
            hash_u64(hasher, record.acl.max_lease_secs);
            hasher.update(&[u8::from(record.acl.allow_offline_cache)]);
            hash_u64(hasher, record.acl.allowed_machines.len() as u64);
            for machine in &record.acl.allowed_machines {
                hash_str(hasher, machine);
            }
            hash_u64(hasher, record.acl.allowed_units.len() as u64);
            for unit in &record.acl.allowed_units {
                hash_str(hasher, unit);
            }
        }
        hash_u64(hasher, self.catalog.revoked_machines_map().len() as u64);
        for (machine, rev) in self.catalog.revoked_machines_map() {
            hash_str(hasher, machine);
            hash_str(hasher, &rev.actor);
            hash_str(hasher, &rev.reason);
            hash_u64(hasher, rev.revoked_ms);
        }
        hash_u64(hasher, self.catalog.audit_queue().len() as u64);
        for event in self.catalog.audit_queue() {
            hash_u64(hasher, event.seq);
            hash_u64(hasher, event.timestamp_ms);
            hasher.update(&[audit_action_tag(event.action)]);
            match &event.outcome {
                crate::journal::SecretAuditOutcome::Allowed => {
                    hasher.update(&[1]);
                }
                crate::journal::SecretAuditOutcome::Denied { reason } => {
                    hasher.update(&[0]);
                    hash_str(hasher, reason);
                }
            }
            let secret_canonical = event.secret_id.as_ref().map(crate::identity::SecretId::canonical_string);
            hash_opt_str(hasher, secret_canonical.as_deref());
            hash_opt_u64(hasher, event.version);
            hash_opt_str(hasher, event.machine.as_deref());
            hash_opt_str(hasher, event.unit.as_deref());
            hash_opt_str(hasher, event.actor.as_deref());
        }
    }
}

const fn audit_action_tag(action: crate::journal::SecretAuditAction) -> u8 {
    match action {
        crate::journal::SecretAuditAction::Put => 1,
        crate::journal::SecretAuditAction::Rotate => 2,
        crate::journal::SecretAuditAction::Fetch => 3,
        crate::journal::SecretAuditAction::RevokeMachine => 4,
        crate::journal::SecretAuditAction::RestoreMachine => 5,
        crate::journal::SecretAuditAction::UkiAttestationDenied => 6,
        crate::journal::SecretAuditAction::RotateKek => 7,
        crate::journal::SecretAuditAction::RevokePrincipal => 8,
        crate::journal::SecretAuditAction::OfflineBreakGlass => 9,
        crate::journal::SecretAuditAction::RegisterCustodianShare => 10,
    }
}

fn hash_bytes(hasher: &mut blake3::Hasher, value: &[u8]) {
    hash_u64(hasher, value.len() as u64);
    hasher.update(value);
}

fn hash_opt_u64(hasher: &mut blake3::Hasher, value: Option<u64>) {
    match value {
        Some(n) => {
            hasher.update(&[1]);
            hash_u64(hasher, n);
        }
        None => {
            hasher.update(&[0]);
        }
    }
}

pub(super) fn hash_u64(hasher: &mut blake3::Hasher, value: u64) {
    hasher.update(&value.to_le_bytes());
}

pub(super) fn hash_str(hasher: &mut blake3::Hasher, value: &str) {
    hash_u64(hasher, value.len() as u64);
    hasher.update(value.as_bytes());
}

fn hash_opt_str(hasher: &mut blake3::Hasher, value: Option<&str>) {
    match value {
        Some(text) => {
            hasher.update(&[1]);
            hash_str(hasher, text);
        }
        None => {
            hasher.update(&[0]);
        }
    }
}
