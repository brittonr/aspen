use super::*;

mod config {
    pub const DEFAULT_STRUCTURAL_SCAN_MAX_NODES: usize = 8_192;
    pub const DEFAULT_STRUCTURAL_SCAN_MAX_DEPTH: usize = 128;
    pub const SENSITIVE_STRUCTURAL_MARKERS: &[&str] =
        molten_preserves_core::inspect::catalog::SENSITIVE_STRUCTURAL_MARKERS;
    pub const AMBIENT_JOB_TOKENS: &[&str] = molten_preserves_core::inspect::catalog::AMBIENT_JOB_TOKENS;

    /// The token classes of the kernel walker: record labels, symbols, strings, byte strings (as
    /// the content ref of their bytes), and strings that parse as canonical content refs.
    pub type StructuralTokenKind = molten_preserves_core::inspect::TokenKind;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct StructuralMatch {
        pub kind: StructuralTokenKind,
        pub token: String,
        pub path: Vec<String>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct StructuralInspectionScope {
        pub record_labels: bool,
        pub symbols: bool,
        pub strings: bool,
        pub byte_strings: bool,
        pub content_refs: bool,
    }

    impl StructuralInspectionScope {
        pub const fn structural_markers() -> Self {
            Self {
                record_labels: true,
                symbols: true,
                strings: false,
                byte_strings: false,
                content_refs: false,
            }
        }

        pub const fn content_refs() -> Self {
            Self {
                record_labels: false,
                symbols: false,
                strings: false,
                byte_strings: false,
                content_refs: true,
            }
        }

        pub const fn all() -> Self {
            Self {
                record_labels: true,
                symbols: true,
                strings: true,
                byte_strings: true,
                content_refs: true,
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct StructuralInspectionLimits {
        pub max_nodes: usize,
        pub max_depth: usize,
    }

    impl Default for StructuralInspectionLimits {
        fn default() -> Self {
            Self {
                max_nodes: DEFAULT_STRUCTURAL_SCAN_MAX_NODES,
                max_depth: DEFAULT_STRUCTURAL_SCAN_MAX_DEPTH,
            }
        }
    }
}
pub use config::*;

// The structural scan is the kernel walker (`molten_preserves_core::inspect`) driven over `IOValue`
// nodes by `scan_bridge`: an explicit stack of open containers in preorder, the first match, the
// first bound failure, and `Embedded` payloads scanned like any other child.

// r[impl molten.preserves_value_inspection.structural_scan]
pub fn find_structural_match<F>(
    value: &IoValue,
    scope: StructuralInspectionScope,
    predicate: F,
) -> Result<Option<StructuralMatch>>
where
    F: FnMut(StructuralTokenKind, &str) -> bool,
{
    find_structural_match_with_limits(value, scope, StructuralInspectionLimits::default(), predicate)
}

pub fn find_structural_match_with_limits<F>(
    value: &IoValue,
    scope: StructuralInspectionScope,
    limits: StructuralInspectionLimits,
    predicate: F,
) -> Result<Option<StructuralMatch>>
where
    F: FnMut(StructuralTokenKind, &str) -> bool,
{
    crate::bridge::scan::find_match(value, scope, limits, predicate)
}

pub fn find_named_structural_marker(value: &IoValue, markers: &[&str]) -> Result<Option<StructuralMatch>> {
    crate::bridge::scan::find_named(value, markers)
}

// r[impl molten.preserves_value_inspection.marker_detection]
pub fn find_sensitive_structural_marker(value: &IoValue) -> Result<Option<StructuralMatch>> {
    find_named_structural_marker(value, SENSITIVE_STRUCTURAL_MARKERS)
}

// r[impl molten.preserves_value_inspection.ambient_token_denial]
pub fn find_ambient_job_token(value: &IoValue) -> Result<Option<StructuralMatch>> {
    find_named_structural_marker(value, AMBIENT_JOB_TOKENS)
}

// r[impl molten.preserves_value_inspection.ref_retention]
pub fn find_structural_content_ref(value: &IoValue, target_ref: &str) -> Result<Option<StructuralMatch>> {
    let target = ContentRef::parse(target_ref)?;
    crate::bridge::scan::find_content_ref(value, &target)
}

pub fn contains_structural_content_ref(value: &IoValue, target_ref: &str) -> Result<bool> {
    Ok(find_structural_content_ref(value, target_ref)?.is_some())
}
