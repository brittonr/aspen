//! Challenge construction, request validation, and capability minting helpers for Break-Glass
//! Local Recovery.

pub(super) fn build_console_challenge(
    anchor: &super::SealedLocalRecoveryAnchor,
    input: &super::IssueConsoleChallengeInput<'_>,
    expires_at_ms: u64,
) -> super::ConsoleRecoveryChallenge {
    let nonce_hex = crate::identity::encoding::encode_lower_hex(&input.entropy);
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::CONSOLE_CHALLENGE_ID_DOMAIN);
    super::journal::hash_field(&mut hasher, &anchor.node_id);
    hasher.update(&anchor.generation.to_le_bytes());
    super::journal::hash_field(&mut hasher, input.key_id);
    super::journal::hash_field(&mut hasher, input.local_console_tty);
    hasher.update(&input.entropy);
    hasher.update(&input.now_ms.to_le_bytes());
    let hex = hasher.finalize().to_hex();
    let short = hex.as_str().get(..20).unwrap_or(hex.as_str());
    debug_assert_eq!(nonce_hex.len(), 64);
    debug_assert!(expires_at_ms >= input.now_ms);
    super::ConsoleRecoveryChallenge {
        challenge_id: alloc::format!("bgch-{short}"),
        node_id: anchor.node_id.clone(),
        generation: anchor.generation,
        key_id: alloc::string::String::from(input.key_id),
        local_console_tty: alloc::string::String::from(input.local_console_tty),
        nonce_hex,
        issued_at_ms: input.now_ms,
        expires_at_ms,
    }
}

pub(super) fn validate_recovery_request_bounds(
    request: &super::BreakGlassRecoveryRequest,
) -> core::result::Result<(), crate::identity::SecretError> {
    crate::identity::validate_actor(&request.actor)?;
    crate::identity::validate_reason(&request.reason)?;
    if request.is_delegation_requested {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "break-glass local recovery capabilities are strictly non-delegable",
        )));
    }
    if request.requested_scopes.is_empty() || request.requested_scopes.len() > 3 {
        return Err(crate::identity::SecretError::validation(
            "break-glass recovery requires 1..=3 local recovery scopes",
        ));
    }
    if request.requested_ttl_secs == 0 || request.requested_ttl_secs > super::BREAK_GLASS_MAX_RECOVERY_TTL_SECS {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "break-glass recovery TTL {}s exceeds hard <= {}s (15m) ceiling",
            request.requested_ttl_secs,
            super::BREAK_GLASS_MAX_RECOVERY_TTL_SECS
        )));
    }
    if let Some(prev) = &request.prev_audit_receipt_ref {
        let Some(hex) = prev.strip_prefix("blake3:") else {
            return Err(crate::identity::SecretError::validation("prev_audit_receipt_ref must start with `blake3:`"));
        };
        let _ =
            crate::identity::encoding::decode_lower_hex_32(hex, crate::identity::FieldName("prev_audit_receipt_ref"))?;
    }
    debug_assert!(!request.is_delegation_requested);
    debug_assert!(request.requested_ttl_secs <= super::BREAK_GLASS_MAX_RECOVERY_TTL_SECS);
    Ok(())
}

pub(super) fn mint_local_recovery_capability(
    node_id: &str,
    request: &super::BreakGlassRecoveryRequest,
    signing_key: &crate::tokens::CapabilityAuthorityKey,
) -> core::result::Result<super::BreakGlassRecoveryCapability, crate::identity::SecretError> {
    let ttl_ms = request
        .requested_ttl_secs
        .checked_mul(1_000)
        .ok_or_else(|| crate::identity::SecretError::validation("recovery TTL overflow"))?;
    let expires_at_ms = request
        .now_ms
        .checked_add(ttl_ms)
        .ok_or_else(|| crate::identity::SecretError::validation("recovery expiry overflow"))?;

    let mut id_hasher = blake3::Hasher::new();
    id_hasher.update(b"aspen.vault.break-glass-cap-id.v1\0");
    super::journal::hash_field(&mut id_hasher, node_id);
    super::journal::hash_field(&mut id_hasher, &request.actor);
    id_hasher.update(&request.now_ms.to_le_bytes());
    id_hasher.update(&expires_at_ms.to_le_bytes());
    let id_hex = id_hasher.finalize().to_hex();
    let short_id = id_hex.as_str().get(..20).unwrap_or(id_hex.as_str());
    let capability_id = alloc::format!("bgcap-{short_id}");

    let secret_id = crate::identity::SecretId::new(
        crate::identity::SecretScope::Machine(alloc::string::String::from(node_id)),
        alloc::string::String::from("break-glass-local-recovery"),
        alloc::string::String::from("capability"),
    )?;
    let claims = crate::tokens::CapabilityClaims {
        token_id: capability_id.clone(),
        machine: alloc::string::String::from(node_id),
        unit: alloc::string::String::from("aspen-break-glass-recovery.service"),
        secret_id,
        expires_ms: expires_at_ms,
    };
    let token = crate::tokens::issue_capability_token(signing_key, &claims)?;
    let capability_ref = alloc::format!("blake3:{}", blake3::hash(token.as_bytes()).to_hex());

    let mut dedup_scopes = request.requested_scopes.clone();
    dedup_scopes.sort();
    dedup_scopes.dedup();
    debug_assert!(!dedup_scopes.is_empty());
    debug_assert!(expires_at_ms >= request.now_ms);

    Ok(super::BreakGlassRecoveryCapability {
        schema: alloc::string::String::from(super::BREAK_GLASS_LOCAL_CAPABILITY_SCHEMA),
        capability_id,
        node_id: alloc::string::String::from(node_id),
        is_delegable: false,
        scopes: dedup_scopes,
        issued_at_ms: request.now_ms,
        expires_at_ms,
        token,
        capability_ref,
    })
}

pub(super) fn verify_offline_shares(
    anchor: &super::SealedLocalRecoveryAnchor,
    shares: &[crate::frost_custody::DomainAssignedKekShare],
    now_ms: u64,
) -> core::result::Result<super::types::VerifiedBreakGlassProof, crate::identity::SecretError> {
    let (kek, receipt) =
        crate::frost_custody::reconstruct_root_kek_two_of_four(&anchor.kek_commitment_blake3, shares, now_ms)?;
    let cap_signing_key = crate::tokens::CapabilityAuthorityKey::from_bytes(blake3::derive_key(
        super::RECOVERY_CAP_KEY_CONTEXT,
        kek.as_bytes(),
    ));
    let domains = receipt.participating_slots.iter().map(|slot| alloc::string::String::from(slot.as_str())).collect();
    Ok(super::types::VerifiedBreakGlassProof {
        recovered_kek: Some(kek),
        cap_signing_key,
        recovery_method: alloc::string::String::from("offline-2-of-4-shares"),
        participating_domains: domains,
    })
}

pub(super) fn is_valid_local_console_tty(path: &str) -> bool {
    if path.is_empty() || path.len() > 64 || path.contains("..") {
        return false;
    }
    let is_valid_prefix = path == "/dev/console"
        || path.starts_with("/dev/ttyS")
        || path.starts_with("/dev/ttyAMA")
        || path.starts_with("/dev/hvc")
        || path.starts_with("/dev/tty");
    is_valid_prefix && path.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/')
}
