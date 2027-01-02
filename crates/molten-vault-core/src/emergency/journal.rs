//! Tamper-evident hash-chained audit receipts for Break-Glass Local Recovery.

/// Tamper-evident hash-chained local audit receipt queued for delayed reconciliation to
/// `molten/observe/1`.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakGlassLocalAuditReceipt {
    pub schema: alloc::string::String,
    pub receipt_id: alloc::string::String,
    pub node_id: alloc::string::String,
    pub generation: u64,
    pub actor: alloc::string::String,
    pub reason: alloc::string::String,
    pub recovery_method: alloc::string::String,
    pub participating_domains: alloc::vec::Vec<alloc::string::String>,
    pub capability_ref: alloc::string::String,
    pub requires_network: bool,
    pub requires_raft_quorum: bool,
    pub pending_observe_reconciliation: bool,
    pub mandatory_kek_rotation_required: bool,
    pub prev_receipt_ref: Option<alloc::string::String>,
    pub recorded_at_ms: u64,
    pub receipt_digest_blake3: alloc::string::String,
}

impl BreakGlassLocalAuditReceipt {
    /// Recompute the canonical tamper-evident BLAKE3 digest of this receipt.
    #[must_use]
    pub fn compute_digest_hex(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(super::AUDIT_RECEIPT_DIGEST_DOMAIN);
        hash_field(&mut hasher, &self.schema);
        hash_field(&mut hasher, &self.receipt_id);
        hash_field(&mut hasher, &self.node_id);
        hasher.update(&self.generation.to_le_bytes());
        hash_field(&mut hasher, &self.actor);
        hash_field(&mut hasher, &self.reason);
        hash_field(&mut hasher, &self.recovery_method);
        hasher.update(&(self.participating_domains.len() as u64).to_le_bytes());
        for domain in &self.participating_domains {
            hash_field(&mut hasher, domain);
        }
        hash_field(&mut hasher, &self.capability_ref);
        hasher.update(&[
            u8::from(self.requires_network),
            u8::from(self.requires_raft_quorum),
            u8::from(self.pending_observe_reconciliation),
            u8::from(self.mandatory_kek_rotation_required),
        ]);
        match &self.prev_receipt_ref {
            Some(prev) => {
                hasher.update(&[1]);
                hash_field(&mut hasher, prev);
            }
            None => {
                hasher.update(&[0]);
            }
        }
        hasher.update(&self.recorded_at_ms.to_le_bytes());
        let hex = alloc::string::String::from(hasher.finalize().to_hex().as_str());
        debug_assert_eq!(hex.len(), 64);
        debug_assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
        hex
    }

    /// Verify tamper-evidence and zero-network / zero-Raft / mandatory-rotation invariants.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Unauthorized`] if any field was tampered with.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn verify_integrity(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.schema != super::BREAK_GLASS_LOCAL_AUDIT_RECEIPT_SCHEMA {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "invalid break-glass local audit receipt schema",
            )));
        }
        if self.requires_network || self.requires_raft_quorum || !self.mandatory_kek_rotation_required {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "break-glass local audit receipt violates zero-network/zero-Raft/rotation invariants",
            )));
        }
        let expected = self.compute_digest_hex();
        if !crate::identity::encoding::ct_eq_str([&self.receipt_digest_blake3, &expected]) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "break-glass local audit receipt digest verification failed (tampered receipt)",
            )));
        }
        Ok(())
    }
}

/// Verify an entire hash-chained sequence of [`BreakGlassLocalAuditReceipt`] records fail-closed.
///
/// # Errors
/// Returns [`crate::identity::SecretError::Unauthorized`] if any receipt is tampered with or the
/// chain linkage (`prev_receipt_ref`) is broken.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn verify_break_glass_audit_chain(
    receipts: &[BreakGlassLocalAuditReceipt],
) -> core::result::Result<(), crate::identity::SecretError> {
    let mut expected_prev: Option<alloc::string::String> = None;
    for receipt in receipts {
        receipt.verify_integrity()?;
        if receipt.prev_receipt_ref != expected_prev {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "break-glass local audit chain linkage mismatch",
            )));
        }
        expected_prev = Some(alloc::format!("blake3:{}", receipt.receipt_digest_blake3));
    }
    Ok(())
}

pub(super) fn build_local_audit_receipt(
    anchor: &super::SealedLocalRecoveryAnchor,
    request: &super::BreakGlassRecoveryRequest,
    verified: &super::types::VerifiedBreakGlassProof,
    capability_ref: &str,
) -> BreakGlassLocalAuditReceipt {
    let mut receipt = BreakGlassLocalAuditReceipt {
        schema: alloc::string::String::from(super::BREAK_GLASS_LOCAL_AUDIT_RECEIPT_SCHEMA),
        receipt_id: alloc::string::String::new(),
        node_id: anchor.node_id.clone(),
        generation: anchor.generation,
        actor: request.actor.clone(),
        reason: request.reason.clone(),
        recovery_method: verified.recovery_method.clone(),
        participating_domains: verified.participating_domains.clone(),
        capability_ref: alloc::string::String::from(capability_ref),
        requires_network: false,
        requires_raft_quorum: false,
        pending_observe_reconciliation: true,
        mandatory_kek_rotation_required: true,
        prev_receipt_ref: request.prev_audit_receipt_ref.clone(),
        recorded_at_ms: request.now_ms,
        receipt_digest_blake3: alloc::string::String::new(),
    };
    let provisional_digest = receipt.compute_digest_hex();
    let short = provisional_digest.get(..24).unwrap_or(provisional_digest.as_str());
    receipt.receipt_id = alloc::format!("bglog-{short}");
    receipt.receipt_digest_blake3 = receipt.compute_digest_hex();
    debug_assert!(!receipt.requires_network && !receipt.requires_raft_quorum);
    debug_assert_eq!(receipt.receipt_digest_blake3.len(), 64);
    receipt
}

pub(super) fn hash_field(hasher: &mut blake3::Hasher, value: &str) {
    hasher.update(&(value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
}
