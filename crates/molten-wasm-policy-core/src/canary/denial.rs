//! Typed fail-closed errors for shadow Wasm upgrade policy admission.

/// Exact typed fail-closed errors for shadow Wasm upgrade policy admission.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ShadowAdmissionError {
    UnsupportedSchema {
        schema: alloc::string::String,
    },
    InvalidIdentifier {
        field: &'static str,
        value: alloc::string::String,
    },
    InvalidDigest {
        field: &'static str,
        value: alloc::string::String,
    },
    ProfileMismatch {
        expected: alloc::string::String,
        declared: alloc::string::String,
    },
    MemoryPagesExceeded {
        requested: u32,
        max_pages: u32,
    },
    ZeroFuelBudget,
    CapabilityCountExceeded {
        field: &'static str,
        count: usize,
        max: usize,
    },
    CapabilityNotGranted {
        capability: alloc::string::String,
    },
    ReceiptDigestMismatch {
        expected: alloc::string::String,
        actual: alloc::string::String,
    },
}

impl core::fmt::Display for ShadowAdmissionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnsupportedSchema { schema } => write!(f, "unsupported shadow Wasm admission schema '{schema}'"),
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::ProfileMismatch { expected, declared } => {
                write!(f, "shadow Wasm profile mismatch: expected '{expected}', declared '{declared}'")
            }
            Self::MemoryPagesExceeded { requested, max_pages } => {
                write!(f, "shadow Wasm linear memory pages {requested} exceeds limit {max_pages}")
            }
            Self::ZeroFuelBudget => write!(f, "shadow Wasm upgrade requires a non-zero deterministic fuel budget"),
            Self::CapabilityCountExceeded { field, count, max } => {
                write!(f, "{field} capability count {count} exceeds maximum {max}")
            }
            Self::CapabilityNotGranted { capability } => {
                write!(f, "shadow Wasm candidate requires ungranted capability '{capability}'")
            }
            Self::ReceiptDigestMismatch { expected, actual } => {
                write!(f, "shadow Wasm admission receipt_digest mismatch: expected {expected}, actual {actual}")
            }
        }
    }
}

impl core::error::Error for ShadowAdmissionError {}
