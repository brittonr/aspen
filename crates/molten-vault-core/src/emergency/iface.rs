//! External hardware verification and key-unseal ports for Break-Glass Local Recovery.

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
/// hardware signature verified against the public key in [`super::SealedLocalRecoveryAnchor`]).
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

/// External hardware ports required by [`super::BreakGlassLocalRecoveryMachine::execute`] for the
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
