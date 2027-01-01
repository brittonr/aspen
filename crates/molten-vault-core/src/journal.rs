//! Auditable secret authority event types (plaintext-free, bounded ring-buffer records).

/// Auditable secret authority operation class.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum SecretAuditAction {
    Put,
    Rotate,
    Fetch,
    RevokeMachine,
    RestoreMachine,
    UkiAttestationDenied,
    RotateKek,
    RevokePrincipal,
    OfflineBreakGlass,
    RegisterCustodianShare,
}

/// Decision outcome recorded on every audit event.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum SecretAuditOutcome {
    Allowed,
    Denied { reason: alloc::string::String },
}

/// Append-only (ring-buffered) audit record. Never contains plaintext or ciphertext.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretAuditEvent {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub action: SecretAuditAction,
    pub outcome: SecretAuditOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret_id: Option<crate::identity::SecretId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<alloc::string::String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<alloc::string::String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<alloc::string::String>,
}
