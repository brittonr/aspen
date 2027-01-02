//! Retention vocabulary: classes, pin sources, actions, admission kinds, decisions, and the
//! bounds every retention artifact obeys.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod classes {
    pub const CLASS_EPHEMERAL_CACHE: &str = "ephemeral-cache";
    pub const CLASS_DEBUG_TRACE: &str = "debug-trace";
    pub const CLASS_REPLAY_SNAPSHOT: &str = "replay-snapshot";
    pub const CLASS_AUDIT_RECEIPT: &str = "audit-receipt";
    pub const CLASS_DURABLE_VALUE: &str = "durable-value";
    pub const CLASS_PUBLIC_ARTIFACT: &str = "public-artifact";
    pub const CLASS_PRIVATE_SECRET_REF: &str = "private-secret-ref";
    pub const CLASS_UPGRADE_ROLLBACK: &str = "upgrade-rollback";
    pub const CLASS_LEGAL_HOLD: &str = "legal-hold";

    pub const CLASSES: &[&str] = &[
        CLASS_EPHEMERAL_CACHE,
        CLASS_DEBUG_TRACE,
        CLASS_REPLAY_SNAPSHOT,
        CLASS_AUDIT_RECEIPT,
        CLASS_DURABLE_VALUE,
        CLASS_PUBLIC_ARTIFACT,
        CLASS_PRIVATE_SECRET_REF,
        CLASS_UPGRADE_ROLLBACK,
        CLASS_LEGAL_HOLD,
    ];
}

mod core_sources {
    pub const SOURCE_ACTIVE_SESSION: &str = "active-session";
    pub const SOURCE_ARTIFACT: &str = "artifact";
    pub const SOURCE_BLOB: &str = "blob";
    pub const SOURCE_RECEIPT: &str = "receipt";
    pub const SOURCE_SNAPSHOT: &str = "snapshot";
    pub const SOURCE_TRANSCRIPT: &str = "transcript";
    pub const SOURCE_DOC: &str = "doc";
    pub const SOURCE_POLICY: &str = "policy";
}

mod extended_sources {
    use super::core_sources::*;

    pub const SOURCE_UPGRADE: &str = "upgrade";
    pub const SOURCE_STORAGE_REF: &str = "storage-ref";
    pub const SOURCE_REMOTE_CACHE: &str = "remote-cache";
    pub const SOURCE_EVALUATION_CACHE: &str = "evaluation-cache";
    pub const SOURCE_OPERATOR_HOLD: &str = "operator-hold";
    pub const SOURCE_LEGAL_HOLD: &str = "legal-hold";
    pub const SOURCE_SECRET_REDACTION: &str = "secret-redaction";

    pub const PIN_SOURCES: &[&str] = &[
        SOURCE_ACTIVE_SESSION,
        SOURCE_ARTIFACT,
        SOURCE_BLOB,
        SOURCE_RECEIPT,
        SOURCE_SNAPSHOT,
        SOURCE_TRANSCRIPT,
        SOURCE_DOC,
        SOURCE_POLICY,
        SOURCE_UPGRADE,
        SOURCE_STORAGE_REF,
        SOURCE_REMOTE_CACHE,
        SOURCE_EVALUATION_CACHE,
        SOURCE_OPERATOR_HOLD,
        SOURCE_LEGAL_HOLD,
        SOURCE_SECRET_REDACTION,
    ];
}

mod actions {
    pub const ACTION_PIN: &str = "pin";
    pub const ACTION_UNPIN: &str = "unpin";
    pub const ACTION_RETAIN: &str = "retain";
    pub const ACTION_ELIGIBILITY: &str = "eligibility";
    pub const ACTION_DELETE: &str = "delete";
    pub const ACTION_TOMBSTONE: &str = "tombstone";
    pub const ACTION_REDACT: &str = "redact";
    pub const ACTION_COMPACT: &str = "compact";

    pub const ACTIONS: &[&str] = &[
        ACTION_PIN,
        ACTION_UNPIN,
        ACTION_RETAIN,
        ACTION_ELIGIBILITY,
        ACTION_DELETE,
        ACTION_TOMBSTONE,
        ACTION_REDACT,
        ACTION_COMPACT,
    ];

    /// Whether an action removes, hides, or rewrites the retained object.
    pub fn is_destructive_action(action: &str) -> bool {
        matches!(action, ACTION_DELETE | ACTION_TOMBSTONE | ACTION_REDACT | ACTION_COMPACT)
    }
}

mod admissions {
    pub const ADMISSION_KIND_POLICY: &str = "policy";
    pub const ADMISSION_KIND_AUTHORITY: &str = "authority";
    pub const ADMISSION_KIND_SUPPORTING_EVIDENCE: &str = "supporting-evidence";
    pub const ADMISSION_KIND_REFERENCE_INDEX: &str = "reference-index";
    pub const ADMISSION_KIND_REMOTE_GC: &str = "remote-gc";

    pub const MAX_REFS: u64 = 4096;
    pub const MAX_DIAGNOSTICS: u64 = 128;
    pub const MAX_TEXT_LEN: u64 = 1024;
    const _: () = assert!(MAX_REFS <= 100_000);
    const _: () = assert!(MAX_DIAGNOSTICS <= 10_000);
    const _: () = assert!(MAX_TEXT_LEN <= 4096);

    pub const ADMISSION_KINDS: &[&str] = &[
        ADMISSION_KIND_POLICY,
        ADMISSION_KIND_AUTHORITY,
        ADMISSION_KIND_SUPPORTING_EVIDENCE,
        ADMISSION_KIND_REFERENCE_INDEX,
        ADMISSION_KIND_REMOTE_GC,
    ];
}

pub use self::actions::*;
pub use self::admissions::*;
pub use self::classes::*;
pub use self::core_sources::*;
pub use self::extended_sources::*;

/// Binary gate outcome serialized as `"pass"` or `"deny"`.
#[octet::sealed_enum]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateVerdict {
    Pass,
    Deny,
}

impl GateVerdict {
    /// Canonical lowercase wire token for this gate verdict.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Deny => "deny",
        }
    }

    /// Derive a gate verdict from a collected diagnostics slice (empty passes, non-empty denies).
    #[must_use]
    pub const fn from_diagnostics<T>(diagnostics: &[T]) -> Self {
        if diagnostics.is_empty() { Self::Pass } else { Self::Deny }
    }
}

pub(crate) fn pass_or_deny(is_pass: bool) -> &'static str {
    if is_pass {
        GateVerdict::Pass.as_str()
    } else {
        GateVerdict::Deny.as_str()
    }
}

fn require_member(
    value: &str,
    members: &[&str],
    vocabulary: molten_preserves_core::view::FieldLabel<'_>,
) -> crate::failure::Result<()> {
    if members.contains(&value) {
        return Ok(());
    }
    Err(crate::failure::KernelError::invalid_harness(format!("unsupported {} {value}", vocabulary.as_str())))
}

pub fn validate_class(value: &str) -> crate::failure::Result<()> {
    require_member(value, CLASSES, molten_preserves_core::view::FieldLabel("retention class"))
}

pub fn validate_pin_source(value: &str) -> crate::failure::Result<()> {
    require_member(value, PIN_SOURCES, molten_preserves_core::view::FieldLabel("retention pin source"))
}

pub fn validate_action(value: &str) -> crate::failure::Result<()> {
    require_member(value, ACTIONS, molten_preserves_core::view::FieldLabel("retention action"))
}

pub fn validate_admission_kind(value: &str) -> crate::failure::Result<()> {
    require_member(value, ADMISSION_KINDS, molten_preserves_core::view::FieldLabel("retention admission kind"))
}

pub fn validate_decision(value: &str) -> crate::failure::Result<()> {
    require_member(value, &["pass", "deny"], molten_preserves_core::view::FieldLabel("retention admission decision"))
}

/// Validates one audit step status: a decision, or the presence of an optional link.
pub fn validate_audit_step_status(
    status: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> crate::failure::Result<()> {
    if matches!(status, "pass" | "deny" | "missing" | "present" | "not-required") {
        return Ok(());
    }
    Err(crate::failure::KernelError::invalid_harness(format!("unsupported {}: {status}", label.as_str())))
}
