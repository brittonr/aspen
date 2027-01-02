//! Typed denials of the capability-authority kernel.
//!
//! Each variant's `Display` is the exact message the `molten` shell produced before the extraction,
//! and every variant is classified as an invalid-harness denial, so the shell maps an error back to
//! `Failure::InvalidHarness` with `Failure::from_kernel` and never branches on the text. Messages
//! that nested a rendered shell failure use
//! `molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX`.

use molten_core::nominal::*;
use molten_preserves_core::identity::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub type Result<T, E = KernelError> = core::result::Result<T, E>;

/// A closed vocabulary whose unsupported member renders as `unsupported {vocabulary} {value}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Vocabulary {
    AuthorityIdentityType,
    AuthorityRevocationTarget,
    ClaimSelectorKind,
    UcanVerificationDecision,
    EffectExecutorKind,
    EffectHandlerProfile,
    EffectDecision,
    EffectTransferPolicy,
    EffectDeterminismClass,
    EffectReplayClass,
    EffectProfileIntegrationKind,
}

impl Vocabulary {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AuthorityIdentityType => "authority identity type",
            Self::AuthorityRevocationTarget => "authority revocation target",
            Self::ClaimSelectorKind => "claim selector kind",
            Self::UcanVerificationDecision => "UCAN verification decision",
            Self::EffectExecutorKind => "effect manifest executor kind",
            Self::EffectHandlerProfile => "effect handler profile",
            Self::EffectDecision => "effect decision",
            Self::EffectTransferPolicy => "effect handle transfer policy",
            Self::EffectDeterminismClass => "effect determinism class",
            Self::EffectReplayClass => "effect replay class",
            Self::EffectProfileIntegrationKind => "effect profile integration kind",
        }
    }
}

/// How a content-reference denial was reported; the three shell modules rendered it differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RefContext {
    /// Capability tokens: the bare reference diagnostic.
    Bare,
    /// Claim authority: `invalid {label} {value}: ...`.
    Invalid(&'static str),
    /// Authority and effects: `expected canonical content ref for {field}, got {value}: ...`.
    Expected(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum KernelError {
    /// A fixed denial; the text is the shell message.
    Denied(&'static str),
    /// `{field} must not be empty`.
    Empty { field: &'static str },
    /// `unsupported {vocabulary} {value}`.
    Unsupported { vocabulary: Vocabulary, value: String },
    /// A string that must be a canonical content reference is not one.
    ContentRef {
        context: RefContext,
        value: String,
        error: RefError,
    },
    /// A wire reference failed nominal-domain admission.
    NominalReference(ReferenceError),
    /// `duplicate {field} {value}`.
    Duplicate { field: &'static str, value: String },
    /// `duplicate declared effect {effect_id} operation {operation}`.
    DuplicateDeclaredEffect { effect_id: String, operation: String },
    /// `{token} {value} must use lowercase ascii, digits, or effect separators`.
    EffectToken { token: &'static str, value: String },
    /// `attenuated effect handle operation {operation} is not in parent operation set`.
    OperationOutsideParent { operation: String },
    /// `{holder} does not admit effect operation {operation}`.
    OperationNotAdmitted { holder: &'static str, operation: String },
    /// `{holder} {axis} scope does not match request`.
    ScopeMismatch { holder: &'static str, axis: &'static str },
    /// `effect handle kind mismatch: got {actual}, expected {expected}`.
    HandleKindMismatch { actual: String, expected: String },
    /// A shared record reader denied a value; the text is the shell rail's.
    View(molten_preserves_core::view::ViewError),
    /// A count bound was exceeded; the text is the shell's bounded-collection message.
    Bound(molten_preserves_core::bounded::BoundError),
    /// An authority, token, or effect record reader denied a value.
    Record(crate::wire::RecordError),
}

impl From<molten_preserves_core::view::ViewError> for KernelError {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::View(error)
    }
}

impl From<molten_preserves_core::bounded::BoundError> for KernelError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Bound(error)
    }
}

impl From<crate::wire::RecordError> for KernelError {
    fn from(error: crate::wire::RecordError) -> Self {
        Self::Record(error)
    }
}

impl core::fmt::Display for KernelError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Denied(message) => formatter.write_str(message),
            Self::Empty { field } => write!(formatter, "{field} must not be empty"),
            Self::Unsupported { vocabulary, value } => write!(formatter, "unsupported {} {value}", vocabulary.as_str()),
            Self::ContentRef { context, value, error } => content_ref_message(formatter, *context, value, *error),
            Self::NominalReference(error) => write!(formatter, "nominal reference admission failed: {error:?}"),
            Self::Duplicate { field, value } => write!(formatter, "duplicate {field} {value}"),
            Self::DuplicateDeclaredEffect { effect_id, operation } => {
                write!(formatter, "duplicate declared effect {effect_id} operation {operation}")
            }
            Self::EffectToken { token, value } => {
                write!(formatter, "{token} {value} must use lowercase ascii, digits, or effect separators")
            }
            Self::OperationOutsideParent { operation } => {
                write!(formatter, "attenuated effect handle operation {operation} is not in parent operation set")
            }
            Self::OperationNotAdmitted { holder, operation } => {
                write!(formatter, "{holder} does not admit effect operation {operation}")
            }
            Self::ScopeMismatch { holder, axis } => write!(formatter, "{holder} {axis} scope does not match request"),
            Self::HandleKindMismatch { actual, expected } => {
                write!(formatter, "effect handle kind mismatch: got {actual}, expected {expected}")
            }
            Self::View(error) => core::fmt::Display::fmt(error, formatter),
            Self::Bound(error) => core::fmt::Display::fmt(error, formatter),
            Self::Record(error) => core::fmt::Display::fmt(error, formatter),
        }
    }
}

/// The shell rendered a rejected reference as `{error}, got {value}`, then nested that failure's
/// `Display` inside the claim and authority/effects messages.
fn content_ref_message(
    formatter: &mut core::fmt::Formatter<'_>,
    context: RefContext,
    value: &str,
    error: RefError,
) -> core::fmt::Result {
    match context {
        RefContext::Bare => write!(formatter, "{error}, got {value}"),
        RefContext::Invalid(label) => {
            let prefix = molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX;
            write!(formatter, "invalid {label} {value}: {prefix}{error}, got {value}")
        }
        RefContext::Expected(field) => {
            let prefix = molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX;
            write!(formatter, "expected canonical content ref for {field}, got {value}: {prefix}{error}, got {value}")
        }
    }
}

impl core::error::Error for KernelError {}

impl molten_preserves_core::fault::Classified for KernelError {
    /// Every authority-kernel denial is an invalid-harness denial in the shell.
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        molten_preserves_core::fault::FailureKind::InvalidHarness
    }
}

/// Checks that `value` is a canonical `blake3:` content reference, reporting it in `context`.
pub fn check_ref(value: &str, context: RefContext) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| KernelError::ContentRef {
        context,
        value: String::from(value),
        error,
    })
}

/// Checks every reference in `refs`, reporting the first failure in `context`.
pub fn check_refs<'a>(refs: impl IntoIterator<Item = &'a str>, context: RefContext) -> Result<()> {
    refs.into_iter().try_for_each(|reference| check_ref(reference, context))
}

/// Shared `require_ref` and `validate_refs` helpers for modules reporting references under
/// `RefContext::Expected`.
pub(crate) mod expected {
    use super::*;

    /// Checks that `value` is a canonical content reference for `field`.
    pub fn require_ref(value: &str, field: crate::wire::FieldLabel) -> Result<()> {
        check_ref(value, RefContext::Expected(field.0))
    }

    /// Checks every reference in `refs`, reporting the first failure with
    /// `RefContext::Expected(field)`.
    pub fn validate_refs(refs: &[String], field: &'static str) -> Result<()> {
        check_refs(refs.iter().map(String::as_str), RefContext::Expected(field))
    }
}

/// Admits `value` only if it appears in `members`, otherwise denying under `vocabulary`.
pub(crate) fn require_member(value: &str, members: &[&str], vocabulary: Vocabulary) -> Result<()> {
    if members.contains(&value) {
        return Ok(());
    }
    Err(KernelError::Unsupported {
        vocabulary,
        value: String::from(value),
    })
}

/// Yields the diagnostic text of every finding whose predicate fired.
pub(crate) fn failed_findings<const N: usize>(findings: [(bool, &'static str); N]) -> impl Iterator<Item = String> {
    findings
        .into_iter()
        .filter(|(is_failed, _)| *is_failed)
        .map(|(_, diagnostic)| String::from(diagnostic))
}
