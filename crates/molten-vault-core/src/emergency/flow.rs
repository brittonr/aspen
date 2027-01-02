//! Break-Glass Local Recovery state machine and capability minting.

/// Pure `#![no_std]` zero-network, zero-Raft Break-Glass Local Recovery state machine.
#[derive(Clone, Debug)]
pub struct BreakGlassLocalRecoveryMachine {
    anchor: super::SealedLocalRecoveryAnchor,
    phase: super::BreakGlassRecoveryPhase,
    pending_challenges: alloc::collections::BTreeMap<[u8; 32], super::ConsoleRecoveryChallenge>,
    used_challenge_nonces: alloc::collections::BTreeMap<[u8; 32], u64>,
}

impl BreakGlassLocalRecoveryMachine {
    /// Construct a new local recovery state machine anchored to `anchor`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `anchor` is invalid.
    pub fn new(anchor: super::SealedLocalRecoveryAnchor) -> core::result::Result<Self, crate::identity::SecretError> {
        anchor.validate()?;
        Ok(Self {
            anchor,
            phase: super::BreakGlassRecoveryPhase::Idle,
            pending_challenges: alloc::collections::BTreeMap::new(),
            used_challenge_nonces: alloc::collections::BTreeMap::new(),
        })
    }

    #[must_use]
    pub const fn phase(&self) -> super::BreakGlassRecoveryPhase {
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
        input: &super::IssueConsoleChallengeInput<'_>,
    ) -> core::result::Result<super::ConsoleRecoveryChallenge, crate::identity::SecretError> {
        if input.entropy.iter().all(|&b| b == 0) {
            return Err(crate::identity::SecretError::validation("challenge entropy must not be all-zero"));
        }
        if !super::prep::is_valid_local_console_tty(input.local_console_tty) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware-key recovery challenge requires a local serial/TTY console path",
            )));
        }
        if !self.anchor.admitted_hardware_keys.iter().any(|k| k.key_id == input.key_id) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "hardware recovery key is not enrolled in local recovery anchor",
            )));
        }
        if input.ttl_ms == 0 || input.ttl_ms > super::MAX_CONSOLE_CHALLENGE_TTL_MS {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "console challenge TTL {}ms must be within 1..={}ms",
                input.ttl_ms,
                super::MAX_CONSOLE_CHALLENGE_TTL_MS
            )));
        }
        let expires_at_ms = input
            .now_ms
            .checked_add(input.ttl_ms)
            .ok_or_else(|| crate::identity::SecretError::validation("console challenge expiry overflow"))?;

        self.pending_challenges.retain(|_, ch| input.now_ms < ch.expires_at_ms);
        self.used_challenge_nonces.retain(|_, expires_at_ms| input.now_ms < *expires_at_ms);
        if (self.pending_challenges.len() as u64) >= super::MAX_PENDING_CONSOLE_CHALLENGES {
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

        let challenge = super::prep::build_console_challenge(&self.anchor, input, expires_at_ms);
        self.pending_challenges.insert(input.entropy, challenge.clone());
        debug_assert!(expires_at_ms > input.now_ms);
        debug_assert!(self.pending_challenges.contains_key(&input.entropy));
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
        request: &super::BreakGlassRecoveryRequest,
        ports: &super::BreakGlassRecoveryPorts<'_>,
    ) -> core::result::Result<super::BreakGlassRecoveryOutcome, crate::identity::SecretError> {
        if let Err(err) = super::prep::validate_recovery_request_bounds(request) {
            self.phase = super::BreakGlassRecoveryPhase::Denied;
            return Err(err);
        }

        let verified = match &request.proof {
            super::BreakGlassRecoveryProof::OfflineTwoOfFourShares { shares } => {
                super::prep::verify_offline_shares(&self.anchor, shares, request.now_ms)
            }
            super::BreakGlassRecoveryProof::PhysicalHardwareKeyConsole {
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
                self.phase = super::BreakGlassRecoveryPhase::Verified;
                outcome
            }
            Err(err) => {
                self.phase = super::BreakGlassRecoveryPhase::Denied;
                return Err(err);
            }
        };

        let capability =
            super::prep::mint_local_recovery_capability(&self.anchor.node_id, request, &verified.cap_signing_key)?;
        let audit_receipt =
            super::journal::build_local_audit_receipt(&self.anchor, request, &verified, &capability.capability_ref);
        self.phase = super::BreakGlassRecoveryPhase::CapabilityMinted;
        debug_assert_eq!(self.phase, super::BreakGlassRecoveryPhase::CapabilityMinted);
        debug_assert!(!capability.is_delegable);

        Ok(super::BreakGlassRecoveryOutcome {
            recovered_kek: verified.recovered_kek,
            capability,
            audit_receipt,
        })
    }

    fn consume_and_validate_challenge(
        &mut self,
        req: &HardwareConsoleVerificationRequest<'_>,
    ) -> core::result::Result<[u8; 32], crate::identity::SecretError> {
        self.used_challenge_nonces.retain(|_, expires_at_ms| req.now_ms < *expires_at_ms);
        let nonce_bytes = crate::identity::encoding::decode_lower_hex_32(
            req.challenge_nonce_hex,
            crate::identity::FieldName("challenge_nonce_hex"),
        )?;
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
        if (self.used_challenge_nonces.len() as u64) >= super::MAX_USED_CONSOLE_NONCES {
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
        let has_console_mismatch =
            challenge.key_id != req.key_id || challenge.local_console_tty != req.local_console_tty;
        let has_anchor_mismatch =
            challenge.node_id != self.anchor.node_id || challenge.generation != self.anchor.generation;
        if has_console_mismatch || has_anchor_mismatch {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "console recovery challenge binding mismatch",
            )));
        }
        debug_assert!(self.used_challenge_nonces.contains_key(&nonce_bytes));
        debug_assert!(req.now_ms < challenge.expires_at_ms);
        Ok(nonce_bytes)
    }

    fn verify_hardware_console(
        &mut self,
        req: &HardwareConsoleVerificationRequest<'_>,
        ports: &super::BreakGlassRecoveryPorts<'_>,
    ) -> core::result::Result<super::types::VerifiedBreakGlassProof, crate::identity::SecretError> {
        if !super::prep::is_valid_local_console_tty(req.local_console_tty) {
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
        if req.signature_bytes.is_empty()
            || (req.signature_bytes.len() as u64) > super::MAX_HARDWARE_ASSERTION_SIGNATURE_BYTES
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
        ports.hardware_assertion_verifier.verify_hardware_assertion(&super::HardwareConsoleAssertionInput {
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
        debug_assert_eq!(admitted.root_kind, req.root_kind);
        debug_assert!(!public_key_bytes.iter().all(|&b| b == 0));
        Ok(super::types::VerifiedBreakGlassProof {
            recovered_kek: None,
            cap_signing_key,
            recovery_method: alloc::string::String::from("physical-hardware-key-console"),
            participating_domains: alloc::vec![alloc::string::String::from(req.root_kind.as_str())],
        })
    }
}

struct HardwareConsoleVerificationRequest<'a> {
    key_id: &'a str,
    root_kind: crate::frost_custody::HardwareAttestationRootKind,
    local_console_tty: &'a str,
    challenge_nonce_hex: &'a str,
    signature_bytes: &'a [u8],
    now_ms: u64,
}
