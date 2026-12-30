//! Input parameter structs for local break-glass recovery execution.

/// Request to execute offline `2-of-4` share recovery from local share files.
#[derive(Clone, Debug)]
pub struct LocalOfflineShareRecoveryInput {
    pub share_files: Vec<(molten_vault_core::CustodyDomainSlot, std::path::PathBuf)>,
    pub actor: String,
    pub reason: String,
    pub scopes: Vec<molten_vault_core::BreakGlassRecoveryScope>,
    pub ttl_secs: u64,
    pub now_ms: u64,
}

/// Request to execute asymmetric physical hardware-key console recovery at a local TTY/serial
/// device using a challenge previously issued by
/// [`super::LocalBreakGlassRunner::issue_console_challenge`].
#[derive(Clone, Debug)]
pub struct LocalHardwareKeyRecoveryInput {
    pub key_id: String,
    pub root_kind: molten_vault_core::HardwareAttestationRootKind,
    pub local_console_tty: String,
    pub challenge_nonce_hex: String,
    pub signature_bytes: Vec<u8>,
    pub actor: String,
    pub reason: String,
    pub scopes: Vec<molten_vault_core::BreakGlassRecoveryScope>,
    pub ttl_secs: u64,
    pub now_ms: u64,
}
