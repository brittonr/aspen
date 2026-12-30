//! Pure `#![no_std]` anti-lockout Break-Glass Local Recovery state machine.
//!
//! Guarantees that local host/vault recovery NEVER depends on network reachability
//! (`IrohPeerMesh`) or Raft consensus quorum (`molten-raft-runtime`). An operator at the physical
//! console recovers locally via EITHER:
//! 1. Offline `2-of-4` threshold KEK reconstruction using [`crate::threshold::combine_cluster_kek`]
//!    against the locally sealed root commitment, OR
//! 2. Physical hardware-key console recovery verified asymmetrically via
//!    [`HardwareAssertionVerifierPort`] against a public-key-only [`SealedLocalRecoveryAnchor`] and
//!    a machine-issued, single-use, expiring [`ConsoleRecoveryChallenge`] (zero symmetric secrets
//!    in the anchor file; zero caller-chosen challenges; capability signing key obtained via
//!    [`RecoveryCapabilityKeyPort`], never derived from anchor material).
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
/// Maximum lifetime of a machine-issued console recovery challenge in milliseconds (2 minutes).
pub const MAX_CONSOLE_CHALLENGE_TTL_MS: u64 = 120_000;
/// Maximum concurrent pending console recovery challenges tracked by the state machine.
pub const MAX_PENDING_CONSOLE_CHALLENGES: u64 = 64;
/// Maximum consumed single-use challenge nonces retained to block replay.
pub const MAX_USED_CONSOLE_NONCES: u64 = 1_024;
/// Maximum number of locally admitted physical hardware recovery public keys per anchor.
pub const MAX_ADMITTED_HARDWARE_RECOVERY_KEYS: u64 = 8;
/// Maximum byte length of an asymmetric hardware console assertion signature.
pub const MAX_HARDWARE_ASSERTION_SIGNATURE_BYTES: u64 = 4_096;

const RECOVERY_CAP_KEY_CONTEXT: &str = "aspen.vault.break-glass-local-recovery-cap.v1";
const AUDIT_RECEIPT_DIGEST_DOMAIN: &[u8] = b"aspen.vault.break-glass-local-audit-digest.v1\0";
const CONSOLE_CHALLENGE_ID_DOMAIN: &[u8] = b"aspen.vault.break-glass-challenge-id.v1\0";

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

/// Public-key-only physical hardware recovery key entry enrolled in [`SealedLocalRecoveryAnchor`].
///
/// Stores ONLY the asymmetric public key (never a symmetric secret or MAC key), so reading the
/// persisted anchor file gives an attacker ZERO ability to forge console assertions or mint
/// recovery capabilities.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdmittedHardwareRecoveryKey {
    pub key_id: alloc::string::String,
    pub root_kind: crate::frost_custody::HardwareAttestationRootKind,
    pub public_key_hex: alloc::string::String,
}

impl AdmittedHardwareRecoveryKey {
    /// Validate key metadata and public key material.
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
        let bytes =
            crate::identity::encoding::decode_lower_hex_32(&self.public_key_hex, "hardware_key.public_key_hex")?;
        if bytes.iter().all(|&b| b == 0) {
            return Err(crate::identity::SecretError::validation("hardware recovery public key must not be all-zero"));
        }
        Ok(bytes)
    }
}

/// Locally sealed recovery anchor persisted on disk/TPM (zero network, zero Raft, zero symmetric
/// secret material).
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

/// Input parameters for issuing a single-use expiring console recovery challenge.
pub struct IssueConsoleChallengeInput<'a> {
    pub key_id: &'a str,
    pub local_console_tty: &'a str,
    pub entropy: [u8; 32],
    pub now_ms: u64,
    pub ttl_ms: u64,
}

/// Machine-issued, single-use, expiring console challenge preventing replay and caller-chosen
/// nonces.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsoleRecoveryChallenge {
    pub challenge_id: alloc::string::String,
    pub node_id: alloc::string::String,
    pub generation: u64,
    pub key_id: alloc::string::String,
    pub local_console_tty: alloc::string::String,
    pub nonce_hex: alloc::string::String,
    pub issued_at_ms: u64,
    pub expires_at_ms: u64,
}

/// Inputs passed to [`HardwareAssertionVerifierPort::verify_hardware_assertion`].
pub struct HardwareConsoleAssertionInput<'a> {
    pub public_key_bytes: &'a [u8; 32],
    pub root_kind: crate::frost_custody::HardwareAttestationRootKind,
    pub node_id: &'a str,
    pub generation: u64,
    pub key_id: &'a str,
    pub local_console_tty: &'a str,
    pub challenge_nonce: &'a [u8; 32],
    pub signature_bytes: &'a [u8],
}

/// Asymmetric hardware console assertion verification port (physical FIDO2/YubiKey PIV or TPM2
/// hardware signature verified against the public key in [`SealedLocalRecoveryAnchor`]).
pub trait HardwareAssertionVerifierPort {
    /// Returns `true` ONLY when backed by real asymmetric hardware assertion verification.
    fn is_asymmetric_hardware_verifier(&self) -> bool;

    /// Verify the hardware-produced asymmetric signature over the machine-issued challenge.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Unauthorized`] on any verification failure.
    fn verify_hardware_assertion(
        &self,
        input: &HardwareConsoleAssertionInput<'_>,
    ) -> core::result::Result<(), crate::identity::SecretError>;
}

/// Fail-closed default [`HardwareAssertionVerifierPort`] denying admission until Wave 2 binds a
/// real FIDO2/PIV/TPM2 verifier adapter.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct UnwiredHardwareAssertionVerifier;

impl HardwareAssertionVerifierPort for UnwiredHardwareAssertionVerifier {
    fn is_asymmetric_hardware_verifier(&self) -> bool {
        false
    }

    fn verify_hardware_assertion(
        &self,
        _input: &HardwareConsoleAssertionInput<'_>,
    ) -> core::result::Result<(), crate::identity::SecretError> {
        Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware console assertion verifier port is not wired (fail-closed)",
        )))
    }
}

/// Hardware/TPM-sealed recovery capability signing key port.
///
/// Guarantees that the signing key for hardware-console recovery capabilities is NEVER derived
/// from public anchor material persisted on disk.
pub trait RecoveryCapabilityKeyPort {
    /// Unseal the local node's recovery capability signing key from TPM/hardware custody.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Unauthorized`] if unavailable or unwired.
    fn unseal_local_recovery_signing_key(
        &self,
        node_id: &str,
        generation: u64,
    ) -> core::result::Result<crate::tokens::CapabilityAuthorityKey, crate::identity::SecretError>;
}

/// Fail-closed default [`RecoveryCapabilityKeyPort`] denying key derivation until a TPM/hardware
/// key-unseal port is bound.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct UnwiredRecoveryCapabilityKeyPort;

impl RecoveryCapabilityKeyPort for UnwiredRecoveryCapabilityKeyPort {
    fn unseal_local_recovery_signing_key(
        &self,
        _node_id: &str,
        _generation: u64,
    ) -> core::result::Result<crate::tokens::CapabilityAuthorityKey, crate::identity::SecretError> {
        Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "local recovery signing key port is not wired (fail-closed)",
        )))
    }
}

/// External hardware ports required by [`BreakGlassLocalRecoveryMachine::execute`] for the
/// physical hardware-key console recovery path.
pub struct BreakGlassRecoveryPorts<'a> {
    pub hardware_assertion_verifier: &'a dyn HardwareAssertionVerifierPort,
    pub recovery_signing_key_port: &'a dyn RecoveryCapabilityKeyPort,
}

impl BreakGlassRecoveryPorts<'static> {
    /// Fail-closed default ports (allows offline `2-of-4` Shamir KEK recovery while denying
    /// unwired hardware-console recovery).
    #[must_use]
    pub const fn fail_closed_unwired() -> Self {
        static UNWIRED_VERIFIER: UnwiredHardwareAssertionVerifier = UnwiredHardwareAssertionVerifier;
        static UNWIRED_KEY_PORT: UnwiredRecoveryCapabilityKeyPort = UnwiredRecoveryCapabilityKeyPort;
        Self {
            hardware_assertion_verifier: &UNWIRED_VERIFIER,
            recovery_signing_key_port: &UNWIRED_KEY_PORT,
        }
    }
}

/// Proof presented at the local console for Break-Glass Local Recovery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BreakGlassRecoveryProof {
    /// Offline `2-of-4` GF(256) Shamir KEK reconstruction (e.g. metal/paper shard + FIDO2/YubiKey).
    OfflineTwoOfFourShares {
        shares: alloc::vec::Vec<crate::frost_custody::DomainAssignedKekShare>,
    },
    /// Asymmetric physical hardware-key console assertion over a machine-issued single-use
    /// [`ConsoleRecoveryChallenge`].
    PhysicalHardwareKeyConsole {
        key_id: alloc::string::String,
        root_kind: crate::frost_custody::HardwareAttestationRootKind,
        local_console_tty: alloc::string::String,
        challenge_nonce_hex: alloc::string::String,
        signature_bytes: alloc::vec::Vec<u8>,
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
    pending_challenges: alloc::collections::BTreeMap<[u8; 32], ConsoleRecoveryChallenge>,
    used_challenge_nonces: alloc::collections::BTreeMap<[u8; 32], u64>,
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
            pending_challenges: alloc::collections::BTreeMap::new(),
            used_challenge_nonces: alloc::collections::BTreeMap::new(),
        })
    }

    #[must_use]
    pub const fn phase(&self) -> BreakGlassRecoveryPhase {
        self.phase
    }

    #[must_use]
    pub fn pending_challenge_count(&self) -> u64 {
        const { assert!(usize::BITS <= u64::BITS) };
        self.pending_challenges.len() as u64
    }

    #[must_use]
    pub fn active_used_nonce_count(&self) -> u64 {
        const { assert!(usize::BITS <= u64::BITS) };
        self.used_challenge_nonces.len() as u64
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

    /// Issue a single-use, expiring console challenge from injected `entropy` bound to an enrolled
    /// hardware recovery key and local serial/TTY console path.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on zero entropy, invalid TTY, unenrolled key,
    /// out-of-bounds TTL, duplicate/replayed nonce, or pending-challenge capacity exhaustion.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn issue_console_challenge(
        &mut self,
        input: &IssueConsoleChallengeInput<'_>,
    ) -> core::result::Result<ConsoleRecoveryChallenge, crate::identity::SecretError> {
        if input.entropy.iter().all(|&b| b == 0) {
            return Err(crate::identity::SecretError::validation("challenge entropy must not be all-zero"));
        }
        if !is_valid_local_console_tty(input.local_console_tty) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware-key recovery challenge requires a local serial/TTY console path",
            )));
        }
        if !self.anchor.admitted_hardware_keys.iter().any(|k| k.key_id == input.key_id) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware recovery key is not enrolled in local recovery anchor",
            )));
        }
        if input.ttl_ms == 0 || input.ttl_ms > MAX_CONSOLE_CHALLENGE_TTL_MS {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "console challenge TTL {}ms must be within 1..={}ms",
                input.ttl_ms,
                MAX_CONSOLE_CHALLENGE_TTL_MS
            )));
        }
        let expires_at_ms = input
            .now_ms
            .checked_add(input.ttl_ms)
            .ok_or_else(|| crate::identity::SecretError::validation("console challenge expiry overflow"))?;

        self.pending_challenges.retain(|_, ch| input.now_ms < ch.expires_at_ms);
        self.used_challenge_nonces.retain(|_, expires_at_ms| input.now_ms < *expires_at_ms);
        if (self.pending_challenges.len() as u64) >= MAX_PENDING_CONSOLE_CHALLENGES {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "pending console recovery challenge limit exceeded",
            )));
        }
        if self.used_challenge_nonces.contains_key(&input.entropy)
            || self.pending_challenges.contains_key(&input.entropy)
        {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "console challenge nonce was already issued or consumed",
            )));
        }

        let challenge = build_console_challenge(&self.anchor, input, expires_at_ms);
        self.pending_challenges.insert(input.entropy, challenge.clone());
        Ok(challenge)
    }

    /// Execute local console break-glass recovery fail-closed.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on invalid TTL (`> 900s`), delegation request,
    /// `< 2` shares, tampered shares, unknown/expired/replayed console challenge, unwired ports,
    /// or failed asymmetric hardware assertion verification.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn execute(
        &mut self,
        request: &BreakGlassRecoveryRequest,
        ports: &BreakGlassRecoveryPorts<'_>,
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
                challenge_nonce_hex,
                signature_bytes,
            } => self.verify_hardware_console(
                &HardwareConsoleVerificationRequest {
                    key_id,
                    root_kind: *root_kind,
                    local_console_tty,
                    challenge_nonce_hex,
                    signature_bytes,
                    now_ms: request.now_ms,
                },
                ports,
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

    fn consume_and_validate_challenge(
        &mut self,
        req: &HardwareConsoleVerificationRequest<'_>,
    ) -> core::result::Result<[u8; 32], crate::identity::SecretError> {
        self.used_challenge_nonces.retain(|_, expires_at_ms| req.now_ms < *expires_at_ms);
        let nonce_bytes =
            crate::identity::encoding::decode_lower_hex_32(req.challenge_nonce_hex, "challenge_nonce_hex")?;
        if self.used_challenge_nonces.contains_key(&nonce_bytes) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "console challenge nonce was already consumed (replay denied)",
            )));
        }
        let Some(challenge) = self.pending_challenges.remove(&nonce_bytes) else {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "console challenge is unknown or was not issued by this recovery machine",
            )));
        };
        if req.now_ms >= challenge.expires_at_ms {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "console recovery challenge has expired",
            )));
        }
        if (self.used_challenge_nonces.len() as u64) >= MAX_USED_CONSOLE_NONCES {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "consumed console challenge nonce ledger is full (fail-closed)",
            )));
        }
        // Consume unexpired single-use challenge immediately regardless of downstream check outcome
        // and retain until its expiry so expired entries are pruned on long-lived nodes.
        self.used_challenge_nonces.insert(nonce_bytes, challenge.expires_at_ms);

        if req.now_ms < challenge.issued_at_ms {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "console recovery challenge has expired",
            )));
        }
        if challenge.key_id != req.key_id
            || challenge.local_console_tty != req.local_console_tty
            || challenge.node_id != self.anchor.node_id
            || challenge.generation != self.anchor.generation
        {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "console recovery challenge binding mismatch",
            )));
        }
        Ok(nonce_bytes)
    }

    fn verify_hardware_console(
        &mut self,
        req: &HardwareConsoleVerificationRequest<'_>,
        ports: &BreakGlassRecoveryPorts<'_>,
    ) -> core::result::Result<VerifiedBreakGlassProof, crate::identity::SecretError> {
        if !is_valid_local_console_tty(req.local_console_tty) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware-key recovery requires a local serial/TTY console path",
            )));
        }
        if !ports.hardware_assertion_verifier.is_asymmetric_hardware_verifier() {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware console assertion verifier must be asymmetric and hardware-backed (fail-closed)",
            )));
        }
        let nonce_bytes = self.consume_and_validate_challenge(req)?;
        if req.signature_bytes.is_empty() || (req.signature_bytes.len() as u64) > MAX_HARDWARE_ASSERTION_SIGNATURE_BYTES
        {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware console assertion signature length is out of bounds",
            )));
        }
        let Some(admitted) = self.anchor.admitted_hardware_keys.iter().find(|k| k.key_id == req.key_id) else {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware recovery key is not enrolled in local recovery anchor",
            )));
        };
        if admitted.root_kind != req.root_kind {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware recovery key root kind mismatch",
            )));
        }
        let public_key_bytes = admitted.validate()?;
        ports.hardware_assertion_verifier.verify_hardware_assertion(&HardwareConsoleAssertionInput {
            public_key_bytes: &public_key_bytes,
            root_kind: req.root_kind,
            node_id: &self.anchor.node_id,
            generation: self.anchor.generation,
            key_id: req.key_id,
            local_console_tty: req.local_console_tty,
            challenge_nonce: &nonce_bytes,
            signature_bytes: req.signature_bytes,
        })?;

        let cap_signing_key = ports
            .recovery_signing_key_port
            .unseal_local_recovery_signing_key(&self.anchor.node_id, self.anchor.generation)?;
        Ok(VerifiedBreakGlassProof {
            recovered_kek: None,
            cap_signing_key,
            recovery_method: alloc::string::String::from("physical-hardware-key-console"),
            participating_domains: alloc::vec![alloc::string::String::from(req.root_kind.as_str())],
        })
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

struct HardwareConsoleVerificationRequest<'a> {
    key_id: &'a str,
    root_kind: crate::frost_custody::HardwareAttestationRootKind,
    local_console_tty: &'a str,
    challenge_nonce_hex: &'a str,
    signature_bytes: &'a [u8],
    now_ms: u64,
}

struct VerifiedBreakGlassProof {
    recovered_kek: Option<crate::policy::ClusterKek>,
    cap_signing_key: crate::tokens::CapabilityAuthorityKey,
    recovery_method: alloc::string::String,
    participating_domains: alloc::vec::Vec<alloc::string::String>,
}

fn build_console_challenge(
    anchor: &SealedLocalRecoveryAnchor,
    input: &IssueConsoleChallengeInput<'_>,
    expires_at_ms: u64,
) -> ConsoleRecoveryChallenge {
    let nonce_hex = crate::identity::encoding::encode_lower_hex(&input.entropy);
    let mut hasher = blake3::Hasher::new();
    hasher.update(CONSOLE_CHALLENGE_ID_DOMAIN);
    hash_field(&mut hasher, &anchor.node_id);
    hasher.update(&anchor.generation.to_le_bytes());
    hash_field(&mut hasher, input.key_id);
    hash_field(&mut hasher, input.local_console_tty);
    hasher.update(&input.entropy);
    hasher.update(&input.now_ms.to_le_bytes());
    let hex = hasher.finalize().to_hex();
    let short = hex.as_str().get(..20).unwrap_or(hex.as_str());
    ConsoleRecoveryChallenge {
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
