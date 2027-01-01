//! Offline quorum-bypass break-glass receipts and threshold KEK reconstruction verification.

const BREAK_GLASS_ID_DOMAIN: &[u8] = b"aspen.vault.offline-break-glass-id.v1\0";

/// One custodian's non-secret attestation included in an [`OfflineBreakGlassReceipt`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakGlassCustodianAttestation {
    pub custodian_id: alloc::string::String,
    pub share_index: u8,
    pub commitment_blake3: alloc::string::String,
}

/// Explicit quorum-bypass offline recovery receipt requiring dual (or `>= threshold`) distinct
/// custodian shares, recording an audit journal entry, and mandating post-recovery KEK rotation.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfflineBreakGlassReceipt {
    pub schema: alloc::string::String,
    pub receipt_id: alloc::string::String,
    pub custodian_shares: alloc::vec::Vec<BreakGlassCustodianAttestation>,
    pub actor: alloc::string::String,
    pub reason: alloc::string::String,
    pub recovered_kek_commitment_blake3: alloc::string::String,
    pub recovered_ms: u64,
    pub mandatory_kek_rotation_required: bool,
}

impl OfflineBreakGlassReceipt {
    /// Validate this break-glass receipt against `policy` fail-closed.
    ///
    /// Rejects fewer than `policy.threshold` shares, unknown custodians, duplicate custodians,
    /// duplicate Shamir share indices, mismatched commitments, or cleared rotation requirement.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any validation or quorum failure.
    pub fn validate(
        &self,
        policy: &super::ThresholdCustodyPolicy,
    ) -> core::result::Result<(), crate::identity::SecretError> {
        policy.validate()?;
        if self.schema != super::OFFLINE_BREAK_GLASS_SCHEMA {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported break-glass schema `{}` (expected `{}`)",
                self.schema,
                super::OFFLINE_BREAK_GLASS_SCHEMA
            )));
        }
        crate::identity::validate_slug("receipt_id", &self.receipt_id)?;
        crate::identity::validate_actor(&self.actor)?;
        crate::identity::validate_reason(&self.reason)?;
        super::validate_commitment_hex(&self.recovered_kek_commitment_blake3, "recovered_kek_commitment_blake3")?;
        if !self.mandatory_kek_rotation_required {
            return Err(crate::identity::SecretError::validation(
                "offline break-glass receipt must set mandatory_kek_rotation_required = true",
            ));
        }

        let required = usize::from(policy.threshold);
        if self.custodian_shares.len() < required {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "offline break-glass requires at least {required} distinct custodian shares, got {}",
                self.custodian_shares.len()
            )));
        }

        let mut seen_custodians = alloc::collections::BTreeSet::new();
        let mut seen_indices = alloc::collections::BTreeSet::new();
        for att in &self.custodian_shares {
            crate::identity::validate_slug("custodian_id", &att.custodian_id)?;
            if !policy.custodians.contains(&att.custodian_id) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "custodian `{}` is not enrolled in threshold custody policy",
                    att.custodian_id
                )));
            }
            if !seen_custodians.insert(att.custodian_id.as_str()) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "duplicate custodian `{}` in offline break-glass receipt",
                    att.custodian_id
                )));
            }
            if att.share_index == 0 {
                return Err(crate::identity::SecretError::validation("break-glass share_index must be in 1..=255"));
            }
            if !seen_indices.insert(att.share_index) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "duplicate Shamir share index {} in offline break-glass receipt",
                    att.share_index
                )));
            }
            super::validate_commitment_hex(&att.commitment_blake3, "custodian commitment_blake3")?;
            if !crate::identity::encoding::ct_eq_str(&att.commitment_blake3, &self.recovered_kek_commitment_blake3) {
                return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                    "custodian share commitment does not match recovered KEK commitment",
                )));
            }
        }
        Ok(())
    }
}

/// Cryptographically reconstruct the Cluster KEK from custodian-attributed Shamir shares and build
/// a verified [`OfflineBreakGlassReceipt`] with `mandatory_kek_rotation_required = true`.
///
/// Fails closed if fewer than `policy.threshold` distinct enrolled custodians participate, if any
/// custodian or share index is duplicated, or if Shamir reconstruction/commitment verification
/// fails.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on policy, custodian, or cryptographic verification
/// failure.
pub fn verify_and_build_break_glass_receipt(
    policy: &super::ThresholdCustodyPolicy,
    custodian_shares: &[(&str, &crate::threshold::KekShare)],
    actor: &str,
    reason: &str,
    now_ms: u64,
) -> core::result::Result<(crate::policy::ClusterKek, OfflineBreakGlassReceipt), crate::identity::SecretError> {
    policy.validate()?;
    crate::identity::validate_actor(actor)?;
    crate::identity::validate_reason(reason)?;

    let required = usize::from(policy.threshold);
    if custodian_shares.len() < required {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "offline break-glass requires at least {required} custodian shares, got {}",
            custodian_shares.len()
        )));
    }

    let mut seen_custodians = alloc::collections::BTreeSet::new();
    for &(custodian_id, share) in custodian_shares {
        crate::identity::validate_slug("custodian_id", custodian_id)?;
        if !policy.custodians.contains(custodian_id) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "custodian `{custodian_id}` is not enrolled in threshold custody policy"
            )));
        }
        if !seen_custodians.insert(custodian_id) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate custodian `{custodian_id}` in break-glass quorum"
            )));
        }
        if share.threshold_k != policy.threshold {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "share threshold_k ({}) does not match custody policy threshold ({})",
                share.threshold_k,
                policy.threshold
            )));
        }
    }
    let raw_shares: alloc::vec::Vec<_> = custodian_shares.iter().map(|&(_, share)| share.clone()).collect();
    let attestations: alloc::vec::Vec<_> = custodian_shares
        .iter()
        .map(|&(custodian_id, share)| BreakGlassCustodianAttestation {
            custodian_id: alloc::string::String::from(custodian_id),
            share_index: share.index,
            commitment_blake3: share.commitment_hex(),
        })
        .collect();

    let kek = crate::threshold::combine_cluster_kek(&raw_shares)
        .map_err(|err| crate::identity::SecretError::Crypto(alloc::format!("break-glass KEK unseal failed: {err}")))?;
    drop(raw_shares);

    let recovered_commitment =
        crate::identity::encoding::encode_lower_hex(&crate::threshold::compute_kek_commitment(kek.as_bytes()));
    let receipt_id = compute_break_glass_receipt_id(&attestations, actor, reason, &recovered_commitment, now_ms);
    let receipt = OfflineBreakGlassReceipt {
        schema: alloc::string::String::from(super::OFFLINE_BREAK_GLASS_SCHEMA),
        receipt_id,
        custodian_shares: attestations,
        actor: alloc::string::String::from(actor),
        reason: alloc::string::String::from(reason),
        recovered_kek_commitment_blake3: recovered_commitment,
        recovered_ms: now_ms,
        mandatory_kek_rotation_required: true,
    };
    receipt.validate(policy)?;
    Ok((kek, receipt))
}

fn compute_break_glass_receipt_id(
    attestations: &[BreakGlassCustodianAttestation],
    actor: &str,
    reason: &str,
    recovered_commitment: &str,
    now_ms: u64,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BREAK_GLASS_ID_DOMAIN);
    super::digest::hash_u64(&mut hasher, now_ms);
    super::digest::hash_str(&mut hasher, actor);
    super::digest::hash_str(&mut hasher, reason);
    super::digest::hash_str(&mut hasher, recovered_commitment);
    for att in attestations {
        super::digest::hash_str(&mut hasher, &att.custodian_id);
        hasher.update(&[att.share_index]);
    }
    let hex = hasher.finalize().to_hex();
    let short = hex.as_str().get(..24).unwrap_or(hex.as_str());
    alloc::format!("bg-{short}")
}
