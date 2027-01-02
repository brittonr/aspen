//! Domain-assigned `2-of-4` GF(256) Shamir Cluster KEK splitting and reconstruction.

/// Split a 32-byte Cluster KEK into 4 domain-assigned Shamir GF(256) shares (threshold `k = 2`)
/// directly reusing [`crate::threshold::split_kek`].
///
/// # Errors
/// Returns [`crate::threshold::ThresholdError`] if entropy is insufficient or splitting fails.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn split_root_kek_two_of_four(
    kek: &crate::policy::ClusterKek,
    entropy: &[u8],
) -> core::result::Result<alloc::vec::Vec<super::DomainAssignedKekShare>, crate::threshold::ThresholdError> {
    let raw_shares = crate::threshold::split_kek(
        kek.as_bytes(),
        crate::threshold::SplitScheme {
            threshold_k: super::ROOT_CUSTODY_THRESHOLD_K,
            total_n: super::ROOT_CUSTODY_TOTAL_N,
        },
        entropy,
    )?;
    let slots = super::CustodyDomainSlot::primary_four();
    let mut assigned = alloc::vec::Vec::with_capacity(slots.len());
    for (slot, share) in slots.into_iter().zip(raw_shares) {
        assigned.push(super::DomainAssignedKekShare {
            domain_slot: slot,
            share,
        });
    }
    Ok(assigned)
}

/// Reconstruct the Cluster KEK from `>= 2` distinct domain-assigned Shamir shares, strictly
/// reusing [`crate::threshold::combine_cluster_kek`] and verifying BLAKE3 commitment binding.
///
/// Fails closed on `< 2` shares, duplicate slots, duplicate share indices, mismatched slot-index
/// bindings, tampered shares, or commitment mismatch, zeroizing all intermediate buffers.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on any quorum, domain, or cryptographic failure.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn reconstruct_root_kek_two_of_four(
    expected_commitment_hex: &str,
    shares: &[super::DomainAssignedKekShare],
    now_ms: u64,
) -> core::result::Result<(crate::policy::ClusterKek, super::DomainThresholdKekReceipt), crate::identity::SecretError> {
    let expected_commitment = crate::identity::encoding::decode_lower_hex_32(
        expected_commitment_hex,
        crate::identity::FieldName("expected_kek_commitment_blake3"),
    )?;
    if shares.len() < usize::from(super::ROOT_CUSTODY_THRESHOLD_K) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "2-of-4 threshold KEK reconstruction requires at least {} distinct shares, got {}",
            super::ROOT_CUSTODY_THRESHOLD_K,
            shares.len()
        )));
    }

    let (raw_shares, participating_slots, participating_indices) = validate_primary_domain_entries(shares)?;

    let kek = crate::threshold::combine_cluster_kek(&raw_shares).map_err(|err| {
        crate::identity::SecretError::Crypto(alloc::format!("2-of-4 KEK reconstruction failed: {err}"))
    })?;
    drop(raw_shares);

    let actual_commitment = crate::threshold::compute_kek_commitment(kek.as_bytes());
    if !crate::identity::encoding::ct_eq_bytes(&actual_commitment, &expected_commitment) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "reconstructed Cluster KEK does not match expected root commitment",
        )));
    }

    let kek_commitment_blake3 = crate::identity::encoding::encode_lower_hex(&actual_commitment);
    let receipt_ref =
        compute_domain_kek_receipt_ref(&participating_slots, &participating_indices, &kek_commitment_blake3, now_ms);
    let receipt = super::DomainThresholdKekReceipt {
        schema: alloc::string::String::from(super::DOMAIN_THRESHOLD_KEK_RECEIPT_SCHEMA),
        participating_slots,
        participating_indices,
        kek_commitment_blake3,
        reconstructed_at_ms: now_ms,
        receipt_ref,
    };
    debug_assert!(crate::identity::encoding::ct_eq_bytes(&actual_commitment, &expected_commitment));
    debug_assert!(receipt.participating_slots.len() >= usize::from(super::ROOT_CUSTODY_THRESHOLD_K));
    Ok((kek, receipt))
}

fn validate_primary_domain_entries(
    shares: &[super::DomainAssignedKekShare],
) -> core::result::Result<
    (
        alloc::vec::Vec<crate::threshold::KekShare>,
        alloc::vec::Vec<super::CustodyDomainSlot>,
        alloc::vec::Vec<u8>,
    ),
    crate::identity::SecretError,
> {
    let mut seen_slots = alloc::collections::BTreeSet::new();
    let mut raw_shares = alloc::vec::Vec::with_capacity(shares.len());
    let mut participating_slots = alloc::vec::Vec::with_capacity(shares.len());
    let mut participating_indices = alloc::vec::Vec::with_capacity(shares.len());

    for item in shares {
        let Some(expected_index) = item.domain_slot.primary_shard_index() else {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "secondary approver slot cannot substitute for a primary 2-of-4 KEK shard",
            )));
        };
        if item.share.index != expected_index
            || item.share.threshold_k != super::ROOT_CUSTODY_THRESHOLD_K
            || item.share.total_n != super::ROOT_CUSTODY_TOTAL_N
        {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "share index {} does not match custody domain {} (expected shard {})",
                item.share.index,
                item.domain_slot.as_str(),
                expected_index
            )));
        }
        if !seen_slots.insert(item.domain_slot) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate custody domain slot `{}` in 2-of-4 KEK reconstruction",
                item.domain_slot.as_str()
            )));
        }
        raw_shares.push(item.share.clone());
        participating_slots.push(item.domain_slot);
        participating_indices.push(item.share.index);
    }
    debug_assert_eq!(raw_shares.len(), shares.len());
    debug_assert_eq!(seen_slots.len(), shares.len());
    Ok((raw_shares, participating_slots, participating_indices))
}

fn compute_domain_kek_receipt_ref(
    slots: &[super::CustodyDomainSlot],
    indices: &[u8],
    commitment_hex: &str,
    now_ms: u64,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::DOMAIN_KEK_RECEIPT_DOMAIN);
    hasher.update(&now_ms.to_le_bytes());
    hasher.update(commitment_hex.as_bytes());
    for (slot, &idx) in slots.iter().zip(indices.iter()) {
        hasher.update(slot.as_str().as_bytes());
        hasher.update(&[idx]);
    }
    alloc::format!("blake3:{}", hasher.finalize().to_hex())
}
