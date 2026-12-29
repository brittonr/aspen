//! Pure `#![no_std]` anti-lockout Break-Glass Local Recovery state machine.
//!
//! Guarantees that local host/vault recovery NEVER depends on network reachability
//! (`IrohPeerMesh`) or Raft consensus quorum (`molten-raft-runtime`). An operator at the physical
//! console recovers locally via EITHER:
//! 1. Offline `2-of-4` threshold KEK reconstruction using [`crate::threshold::combine_cluster_kek`]
//!    against the locally sealed root commitment, OR
//! 2. Physical hardware-key console recovery verified directly against a locally sealed
//!    [`SealedLocalRecoveryAnchor`] challenge-response key (never an unauthenticated bypass).
//!
//! On success, emits a strictly local, single-node, non-delegable, `<= 15m` (`900s`) recovery
//! capability and a tamper-evident hash-chained [`BreakGlassLocalAuditReceipt`] tagged for
//! delayed reconciliation to `molten/observe/1`.

/// Canonical schema tag for [`BreakGlassRecoveryCapability`].
pub const BREAK_GLASS_LOCAL_CAPABILITY_SCHEMA: &str = "aspen.vault.break-glass-local-capability.v1";
/// Canonical schema tag for [`BreakGlassLocalAuditReceipt`].
pub const BREAK_GLASS_LOCAL_AUDIT_RECEIPT_SCHEMA: &str = "aspen.vault.break-glass-local-audit-receipt.v1";
/// Canonical schema tag for [`SealedLocalRecoveryAnchor`].
pub const SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA: &str = "aspen.vault.sealed-local-recovery-anchor.v1";
/// Hard upper bound on break-glass local recovery capability TTL in seconds (`<= 15m`).
pub const BREAK_GLASS_MAX_RECOVERY_TTL_SECS: u64 = 900;
/// Maximum number of locally admitted physical hardware recovery keys per anchor.
pub const MAX_ADMITTED_HARDWARE_RECOVERY_KEYS: u64 = 8;

const HW_CONSOLE_MAC_DOMAIN: &[u8] = b"aspen.vault.break-glass-hw-console-mac.v1\0";
const RECOVERY_CAP_KEY_CONTEXT: &str = "aspen.vault.break-glass-local-recovery-cap.v1";
const AUDIT_RECEIPT_DIGEST_DOMAIN: &[u8] = b"aspen.vault.break-glass-local-audit-digest.v1\0";

/// Explicit FSM phase of [`BreakGlassLocalRecoveryMachine`].
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum BreakGlassRecoveryPhase {
    Idle,
    Verified,
    CapabilityMinted,
    Denied,
}

/// Strictly bounded local recovery capability scopes.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum BreakGlassRecoveryScope {
    Unseal,
    Repair,
    ReEnroll,
}

impl BreakGlassRecoveryScope {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unseal => "unseal",
            Self::Repair => "repair",
            Self::ReEnroll => "re-enroll",
        }
    }
}

/// Physical hardware recovery key sealed into the local node anchor for console break-glass.
///
/// Zeroizes verification key material on drop and redacts it in `Debug`.
#[derive(
    Clone,
    Eq,
    PartialEq,
    zeroize::Zeroize,
    zeroize::ZeroizeOnDrop,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(deny_unknown_fields)]
pub struct AdmittedHardwareRecoveryKey {
    pub key_id: alloc::string::String,
    #[zeroize(skip)]
    pub root_kind: crate::frost_custody::HardwareAttestationRootKind,
    pub verification_key_hex: alloc::string::String,
}

impl core::fmt::Debug for AdmittedHardwareRecoveryKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AdmittedHardwareRecoveryKey")
            .field("key_id", &self.key_id)
            .field("root_kind", &self.root_kind)
            .field("verification_key_hex", &"[REDACTED]")
            .finish()
    }
}

impl AdmittedHardwareRecoveryKey {
    /// Validate key metadata and verification material.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on malformed fields or non-hardware
    /// root.
    pub fn validate(&self) -> core::result::Result<[u8; 32], crate::identity::SecretError> {
        crate::identity::validate_slug("hardware_key.key_id", &self.key_id)?;
        match self.root_kind {
            crate::frost_custody::HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv
            | crate::frost_custody::HardwareAttestationRootKind::Tpm2UkiSiliconToCommit => {}
            crate::frost_custody::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId
            | crate::frost_custody::HardwareAttestationRootKind::MacProAppleSiliconSecureEnclave
            | crate::frost_custody::HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary => {
                return Err(crate::identity::SecretError::validation(
                    "console hardware recovery key must be physical FIDO2/YubiKey or TPM2/UKI",
                ));
            }
        }
        let bytes = crate::identity::encoding::decode_lower_hex_32(
            &self.verification_key_hex,
            "hardware_key.verification_key_hex",
        )?;
        if bytes.iter().all(|&b| b == 0) {
            return Err(crate::identity::SecretError::validation(
                "hardware recovery verification key must not be all-zero",
            ));
        }
        Ok(bytes)
    }
}

/// Locally sealed recovery anchor persisted on disk/TPM (zero network or Raft dependency).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedLocalRecoveryAnchor {
    pub schema: alloc::string::String,
    pub node_id: alloc::string::String,
    pub generation: u64,
    pub kek_commitment_blake3: alloc::string::String,
    pub admitted_hardware_keys: alloc::vec::Vec<AdmittedHardwareRecoveryKey>,
}

impl SealedLocalRecoveryAnchor {
    /// Validate structural invariants of the locally sealed anchor.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on malformed fields.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.schema != SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA {
            return Err(crate::identity::SecretError::validation("unsupported local recovery anchor schema"));
        }
        crate::identity::validate_slug("anchor.node_id", &self.node_id)?;
        if self.generation == 0 {
            return Err(crate::identity::SecretError::validation("anchor.generation must be >= 1"));
        }
        let _ = crate::identity::encoding::decode_lower_hex_32(
            &self.kek_commitment_blake3,
            "anchor.kek_commitment_blake3",
        )?;
        if (self.admitted_hardware_keys.len() as u64) > MAX_ADMITTED_HARDWARE_RECOVERY_KEYS {
            return Err(crate::identity::SecretError::validation("too many admitted hardware recovery keys"));
        }
        let mut seen = alloc::collections::BTreeSet::new();
        for key in &self.admitted_hardware_keys {
            let _ = key.validate()?;
            if !seen.insert(key.key_id.as_str()) {
                return Err(crate::identity::SecretError::validation("duplicate hardware recovery key_id"));
            }
        }
        Ok(())
    }
}

/// Proof presented at the local console for Break-Glass Local Recovery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BreakGlassRecoveryProof {
    /// Offline `2-of-4` GF(256) Shamir KEK reconstruction (e.g. metal/paper shard + FIDO2/YubiKey).
    OfflineTwoOfFourShares {
        shares: alloc::vec::Vec<crate::frost_custody::DomainAssignedKekShare>,
    },
    /// Physical hardware-key console challenge-response proof verified against local anchor.
    PhysicalHardwareKeyConsole {
        key_id: alloc::string::String,
        root_kind: crate::frost_custody::HardwareAttestationRootKind,
        local_console_tty: alloc::string::String,
        challenge_nonce_blake3: alloc::string::String,
        response_mac_blake3: alloc::string::String,
    },
}

/// Parameters for executing local break-glass recovery (strictly injected clock, zero I/O).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BreakGlassRecoveryRequest {
    pub actor: alloc::string::String,
    pub reason: alloc::string::String,
    pub requested_scopes: alloc::vec::Vec<BreakGlassRecoveryScope>,
    pub requested_ttl_secs: u64,
    pub is_delegation_requested: bool,
    pub prev_audit_receipt_ref: Option<alloc::string::String>,
    pub now_ms: u64,
    pub proof: BreakGlassRecoveryProof,
}

/// Strictly local, single-node, non-delegable, `<= 15m` recovery capability minted by break-glass.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakGlassRecoveryCapability {
    pub schema: alloc::string::String,
    pub capability_id: alloc::string::String,
    pub node_id: alloc::string::String,
    pub is_delegable: bool,
    pub scopes: alloc::vec::Vec<BreakGlassRecoveryScope>,
    pub issued_at_ms: u64,
    pub expires_at_ms: u64,
    pub token: alloc::string::String,
    pub capability_ref: alloc::string::String,
}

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
        hasher.update(AUDIT_RECEIPT_DIGEST_DOMAIN);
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
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }

    /// Verify tamper-evidence and zero-network / zero-Raft / mandatory-rotation invariants.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Unauthorized`] if any field was tampered with.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn verify_integrity(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.schema != BREAK_GLASS_LOCAL_AUDIT_RECEIPT_SCHEMA {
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
        if !crate::identity::encoding::ct_eq_str(&self.receipt_digest_blake3, &expected) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "break-glass local audit receipt digest verification failed (tampered receipt)",
            )));
        }
        Ok(())
    }
}

/// Output produced when [`BreakGlassLocalRecoveryMachine::execute`] succeeds.
#[derive(Clone, Debug)]
pub struct BreakGlassRecoveryOutcome {
    pub recovered_kek: Option<crate::policy::ClusterKek>,
    pub capability: BreakGlassRecoveryCapability,
    pub audit_receipt: BreakGlassLocalAuditReceipt,
}

/// Pure `#![no_std]` zero-network, zero-Raft Break-Glass Local Recovery state machine.
#[derive(Clone, Debug)]
pub struct BreakGlassLocalRecoveryMachine {
    anchor: SealedLocalRecoveryAnchor,
    phase: BreakGlassRecoveryPhase,
}

impl BreakGlassLocalRecoveryMachine {
    /// Construct a new local recovery state machine anchored to `anchor`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `anchor` is invalid.
    pub fn new(anchor: SealedLocalRecoveryAnchor) -> core::result::Result<Self, crate::identity::SecretError> {
        anchor.validate()?;
        Ok(Self {
            anchor,
            phase: BreakGlassRecoveryPhase::Idle,
        })
    }

    #[must_use]
    pub const fn phase(&self) -> BreakGlassRecoveryPhase {
        self.phase
    }

    /// Structural anti-lockout invariant: local recovery NEVER requires network reachability.
    #[must_use]
    pub const fn requires_network(&self) -> bool {
        false
    }

    /// Structural anti-lockout invariant: local recovery NEVER requires Raft consensus quorum.
    #[must_use]
    pub const fn requires_raft_quorum(&self) -> bool {
        false
    }

    /// Execute local console break-glass recovery fail-closed.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on invalid TTL (`> 900s`), delegation request,
    /// `< 2` shares, tampered shares, invalid console path, or failed hardware-key proof.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn execute(
        &mut self,
        request: &BreakGlassRecoveryRequest,
    ) -> core::result::Result<BreakGlassRecoveryOutcome, crate::identity::SecretError> {
        if let Err(err) = validate_recovery_request_bounds(request) {
            self.phase = BreakGlassRecoveryPhase::Denied;
            return Err(err);
        }

        let verified = match &request.proof {
            BreakGlassRecoveryProof::OfflineTwoOfFourShares { shares } => {
                self.verify_offline_shares(shares, request.now_ms)
            }
            BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
                key_id,
                root_kind,
                local_console_tty,
                challenge_nonce_blake3,
                response_mac_blake3,
            } => self.verify_hardware_console(
                key_id,
                *root_kind,
                local_console_tty,
                challenge_nonce_blake3,
                response_mac_blake3,
            ),
        };

        let verified = match verified {
            Ok(outcome) => {
                self.phase = BreakGlassRecoveryPhase::Verified;
                outcome
            }
            Err(err) => {
                self.phase = BreakGlassRecoveryPhase::Denied;
                return Err(err);
            }
        };

        let capability = mint_local_recovery_capability(&self.anchor.node_id, request, &verified.cap_signing_key)?;
        let audit_receipt = build_local_audit_receipt(&self.anchor, request, &verified, &capability.capability_ref);
        self.phase = BreakGlassRecoveryPhase::CapabilityMinted;

        Ok(BreakGlassRecoveryOutcome {
            recovered_kek: verified.recovered_kek,
            capability,
            audit_receipt,
        })
    }

    fn verify_offline_shares(
        &self,
        shares: &[crate::frost_custody::DomainAssignedKekShare],
        now_ms: u64,
    ) -> core::result::Result<VerifiedBreakGlassProof, crate::identity::SecretError> {
        let (kek, receipt) =
            crate::frost_custody::reconstruct_root_kek_two_of_four(&self.anchor.kek_commitment_blake3, shares, now_ms)?;
        let cap_signing_key = crate::tokens::CapabilityAuthorityKey::from_bytes(blake3::derive_key(
            RECOVERY_CAP_KEY_CONTEXT,
            kek.as_bytes(),
        ));
        let domains =
            receipt.participating_slots.iter().map(|slot| alloc::string::String::from(slot.as_str())).collect();
        Ok(VerifiedBreakGlassProof {
            recovered_kek: Some(kek),
            cap_signing_key,
            recovery_method: alloc::string::String::from("offline-2-of-4-shares"),
            participating_domains: domains,
        })
    }

    fn verify_hardware_console(
        &self,
        key_id: &str,
        root_kind: crate::frost_custody::HardwareAttestationRootKind,
        local_console_tty: &str,
        challenge_nonce_blake3: &str,
        response_mac_blake3: &str,
    ) -> core::result::Result<VerifiedBreakGlassProof, crate::identity::SecretError> {
        if !is_valid_local_console_tty(local_console_tty) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware-key recovery requires a local serial/TTY console path",
            )));
        }
        let challenge_bytes =
            crate::identity::encoding::decode_lower_hex_32(challenge_nonce_blake3, "challenge_nonce_blake3")?;
        let _ = crate::identity::encoding::decode_lower_hex_32(response_mac_blake3, "response_mac_blake3")?;
        let Some(admitted) = self.anchor.admitted_hardware_keys.iter().find(|k| k.key_id == key_id) else {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware recovery key is not enrolled in local recovery anchor",
            )));
        };
        if admitted.root_kind != root_kind {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware recovery key root kind mismatch",
            )));
        }
        let key_bytes = zeroize::Zeroizing::new(admitted.validate()?);
        let expected_mac = compute_hardware_console_response_mac(&HardwareConsoleMacInput {
            verification_key_bytes: &key_bytes,
            node_id: &self.anchor.node_id,
            generation: self.anchor.generation,
            key_id,
            local_console_tty,
            challenge_nonce: &challenge_bytes,
        });
        if !crate::identity::encoding::ct_eq_str(response_mac_blake3, &expected_mac) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware recovery key challenge-response verification failed",
            )));
        }
        let cap_signing_key = crate::tokens::CapabilityAuthorityKey::from_bytes(blake3::derive_key(
            RECOVERY_CAP_KEY_CONTEXT,
            key_bytes.as_slice(),
        ));
        Ok(VerifiedBreakGlassProof {
            recovered_kek: None,
            cap_signing_key,
            recovery_method: alloc::string::String::from("physical-hardware-key-console"),
            participating_domains: alloc::vec![alloc::string::String::from(root_kind.as_str())],
        })
    }
}

/// Input parameters for [`compute_hardware_console_response_mac`].
pub struct HardwareConsoleMacInput<'a> {
    pub verification_key_bytes: &'a [u8; 32],
    pub node_id: &'a str,
    pub generation: u64,
    pub key_id: &'a str,
    pub local_console_tty: &'a str,
    pub challenge_nonce: &'a [u8; 32],
}

/// Compute the deterministic BLAKE3 keyed MAC expected for physical hardware-key console recovery.
#[must_use]
pub fn compute_hardware_console_response_mac(input: &HardwareConsoleMacInput<'_>) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new_keyed(input.verification_key_bytes);
    hasher.update(HW_CONSOLE_MAC_DOMAIN);
    hash_field(&mut hasher, input.node_id);
    hasher.update(&input.generation.to_le_bytes());
    hash_field(&mut hasher, input.key_id);
    hash_field(&mut hasher, input.local_console_tty);
    hasher.update(input.challenge_nonce);
    alloc::string::String::from(hasher.finalize().to_hex().as_str())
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

struct VerifiedBreakGlassProof {
    recovered_kek: Option<crate::policy::ClusterKek>,
    cap_signing_key: crate::tokens::CapabilityAuthorityKey,
    recovery_method: alloc::string::String,
    participating_domains: alloc::vec::Vec<alloc::string::String>,
}

fn validate_recovery_request_bounds(
    request: &BreakGlassRecoveryRequest,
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
    if request.requested_ttl_secs == 0 || request.requested_ttl_secs > BREAK_GLASS_MAX_RECOVERY_TTL_SECS {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "break-glass recovery TTL {}s exceeds hard <= {}s (15m) ceiling",
            request.requested_ttl_secs,
            BREAK_GLASS_MAX_RECOVERY_TTL_SECS
        )));
    }
    if let Some(prev) = &request.prev_audit_receipt_ref {
        let Some(hex) = prev.strip_prefix("blake3:") else {
            return Err(crate::identity::SecretError::validation("prev_audit_receipt_ref must start with `blake3:`"));
        };
        let _ = crate::identity::encoding::decode_lower_hex_32(hex, "prev_audit_receipt_ref")?;
    }
    Ok(())
}

fn mint_local_recovery_capability(
    node_id: &str,
    request: &BreakGlassRecoveryRequest,
    signing_key: &crate::tokens::CapabilityAuthorityKey,
) -> core::result::Result<BreakGlassRecoveryCapability, crate::identity::SecretError> {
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
    hash_field(&mut id_hasher, node_id);
    hash_field(&mut id_hasher, &request.actor);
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

    Ok(BreakGlassRecoveryCapability {
        schema: alloc::string::String::from(BREAK_GLASS_LOCAL_CAPABILITY_SCHEMA),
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

fn build_local_audit_receipt(
    anchor: &SealedLocalRecoveryAnchor,
    request: &BreakGlassRecoveryRequest,
    verified: &VerifiedBreakGlassProof,
    capability_ref: &str,
) -> BreakGlassLocalAuditReceipt {
    let mut receipt = BreakGlassLocalAuditReceipt {
        schema: alloc::string::String::from(BREAK_GLASS_LOCAL_AUDIT_RECEIPT_SCHEMA),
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
    receipt
}

fn is_valid_local_console_tty(path: &str) -> bool {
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

fn hash_field(hasher: &mut blake3::Hasher, value: &str) {
    hasher.update(&(value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
}
