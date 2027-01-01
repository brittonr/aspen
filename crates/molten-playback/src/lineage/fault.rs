/// Fail-closed validation and decoding errors for [`super::MoltenTraceDerivationV1`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum TraceDerivationError {
    UnsupportedSchemaVersion { version: String },
    UnsupportedMode { mode: String },
    InvalidDigest { field: &'static str, value: String },
    ParentLimitExceeded { count: usize, max: usize },
    DuplicateParentTreeId { digest: String },
    UnsortedParentTreeIds,
    RecipeDigestMismatch { expected: String, actual: String },
    ToolClosureDigestMismatch { expected: String, actual: String },
    DerivationIdMismatch { expected: String, actual: String },
    InvalidPreservesEncoding { message: String },
}

impl std::fmt::Display for TraceDerivationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion { version } => {
                write!(f, "unsupported commit derivation schema version: {version}")
            }
            Self::UnsupportedMode { mode } => {
                write!(f, "unsupported Molten trace derivation mode: {mode}")
            }
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a canonical 64-char lowercase BLAKE3 hex digest, got '{value}'")
            }
            Self::ParentLimitExceeded { count, max } => {
                write!(f, "parent_tree_ids count {count} exceeds maximum {max}")
            }
            Self::DuplicateParentTreeId { digest } => {
                write!(f, "duplicate parent_tree_id '{digest}'")
            }
            Self::UnsortedParentTreeIds => {
                write!(f, "parent_tree_ids must be sorted ascending without duplicates")
            }
            Self::RecipeDigestMismatch { expected, actual } => {
                write!(f, "recipe_digest mismatch: expected {expected}, computed {actual}")
            }
            Self::ToolClosureDigestMismatch { expected, actual } => {
                write!(f, "tool_closure_digest mismatch: expected {expected}, computed {actual}")
            }
            Self::DerivationIdMismatch { expected, actual } => {
                write!(f, "derivation_id mismatch: expected {expected}, computed {actual}")
            }
            Self::InvalidPreservesEncoding { message } => {
                write!(f, "invalid Preserves trace derivation encoding: {message}")
            }
        }
    }
}

impl std::error::Error for TraceDerivationError {}
