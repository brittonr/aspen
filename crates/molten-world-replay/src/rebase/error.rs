/// Fail-closed validation and planning errors for policy-rebase early cutoff.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum PolicyRebaseError {
    InvalidDigest {
        field: &'static str,
        value: String,
    },
    InvalidVatId {
        vat_id: String,
    },
    InvalidCapabilityEntry {
        field: &'static str,
    },
    DuplicateVatId {
        vat_id: String,
    },
    VatPolicyHashMismatch {
        vat_id: String,
        expected: String,
        actual: String,
    },
    BaselineVatMismatch {
        baseline_vat: String,
        surface_vat: String,
    },
    VatLimitExceeded {
        count: usize,
        max: usize,
    },
    CapabilityLimitExceeded {
        count: usize,
        max: usize,
    },
    SurfaceDigestMismatch {
        vat_id: String,
        expected: String,
        actual: String,
    },
    PlanDigestMismatch {
        expected: String,
        actual: String,
    },
    PlanCountMismatch,
    UnsortedDecisions,
    LengthOverflow {
        field: &'static str,
    },
}

impl std::fmt::Display for PolicyRebaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a canonical 64-char lowercase BLAKE3 hex digest, got '{value}'")
            }
            Self::InvalidVatId { vat_id } => {
                write!(f, "invalid vat_id '{vat_id}': must be bounded non-empty trimmed ASCII")
            }
            Self::InvalidCapabilityEntry { field } => {
                write!(f, "invalid capability slice field '{field}': must be bounded non-empty ASCII")
            }
            Self::DuplicateVatId { vat_id } => {
                write!(f, "duplicate vat_id '{vat_id}' in policy rebase input")
            }
            Self::VatPolicyHashMismatch {
                vat_id,
                expected,
                actual,
            } => {
                write!(f, "vat '{vat_id}' surface policy_tree_hash {actual} does not match expected {expected}")
            }
            Self::BaselineVatMismatch {
                baseline_vat,
                surface_vat,
            } => {
                write!(f, "baseline vat_id '{baseline_vat}' does not match embedded surface vat_id '{surface_vat}'")
            }
            Self::VatLimitExceeded { count, max } => {
                write!(f, "vat count {count} exceeds maximum {max}")
            }
            Self::CapabilityLimitExceeded { count, max } => {
                write!(f, "vat capability entry count {count} exceeds maximum {max}")
            }
            Self::SurfaceDigestMismatch {
                vat_id,
                expected,
                actual,
            } => {
                write!(f, "vat '{vat_id}' surface_digest mismatch: expected {expected}, computed {actual}")
            }
            Self::PlanDigestMismatch { expected, actual } => {
                write!(f, "policy rebase plan_digest mismatch: expected {expected}, computed {actual}")
            }
            Self::PlanCountMismatch => {
                write!(f, "policy rebase plan early-cutoff / replay counts do not match decisions")
            }
            Self::UnsortedDecisions => {
                write!(f, "policy rebase plan decisions must be strictly sorted by vat_id")
            }
            Self::LengthOverflow { field } => {
                write!(f, "policy rebase digest field '{field}' length exceeds u64::MAX")
            }
        }
    }
}

impl std::error::Error for PolicyRebaseError {}
