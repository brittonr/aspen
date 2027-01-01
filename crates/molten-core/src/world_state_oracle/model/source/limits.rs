#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const MAX_ORACLE_ROWS: usize = 256;
pub const MAX_ORACLE_KEY_BYTES: usize = 256;
pub const MAX_ORACLE_VALUE_BYTES: usize = 4_096;
pub const MAX_ORACLE_DIAGNOSTICS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalBounds {
    pub max_rows: usize,
    pub max_key_bytes: usize,
    pub max_value_bytes: usize,
    pub max_diagnostics: usize,
}

impl ExternalBounds {
    pub const fn standard() -> Self {
        Self {
            max_rows: MAX_ORACLE_ROWS,
            max_key_bytes: MAX_ORACLE_KEY_BYTES,
            max_value_bytes: MAX_ORACLE_VALUE_BYTES,
            max_diagnostics: MAX_ORACLE_DIAGNOSTICS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalOriginDescriptor {
    pub schema: String,
    pub repository: String,
    pub revision: String,
    pub adapter_version: String,
    pub backend_format: String,
    pub imported_scope: Vec<String>,
    pub build_inputs: Vec<String>,
    pub notice_refs: Vec<String>,
    pub contract_refs: Vec<String>,
    pub remotes_enabled: bool,
    pub vec1_enabled: bool,
    pub build_ref: String,
    pub bounds: ExternalBounds,
}
