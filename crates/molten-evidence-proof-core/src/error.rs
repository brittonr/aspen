//! The kernel's typed refusals.
//!
//! Every refusal keeps the class the `molten` shell reports: an invalid artifact becomes the
//! shell's `InvalidHarness` failure and a divergence becomes its `HarnessDivergence`. `Display`
//! renders the same text as the shell failure, so a refusal nested inside another diagnostic reads
//! exactly as it did before the kernel was extracted.

/// A refusal of the evidence and proof kernels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceError {
    /// A malformed, unbound or policy-violating evidence artifact.
    Invalid(String),
    /// A typed divergence between the expected and the observed decision.
    Divergence(Divergence),
}

/// The fields of a typed divergence, mirroring the shell's `HarnessDivergence`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
    pub kind: String,
    pub step: Option<u64>,
    pub expected: String,
    pub actual: String,
    pub detail: String,
}

impl EvidenceError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }
}

impl core::fmt::Display for EvidenceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(message) => write!(formatter, "invalid harness artifact: {message}"),
            Self::Divergence(divergence) => match divergence.step {
                Some(step) => write!(
                    formatter,
                    "divergence kind={} step={step} expected={} actual={} detail={}",
                    divergence.kind, divergence.expected, divergence.actual, divergence.detail
                ),
                None => write!(
                    formatter,
                    "divergence kind={} expected={} actual={} detail={}",
                    divergence.kind, divergence.expected, divergence.actual, divergence.detail
                ),
            },
        }
    }
}

impl core::error::Error for EvidenceError {}

/// The kernel result.
pub type Result<T, E = EvidenceError> = core::result::Result<T, E>;
