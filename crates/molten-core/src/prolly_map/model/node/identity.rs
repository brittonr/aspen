#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const PROLLY_LEAF_SCHEMA: &str = "molten.prolly-leaf-node.v1";
pub const PROLLY_INTERNAL_SCHEMA: &str = "molten.prolly-internal-node.v1";
pub const PROLLY_ROOT_SCHEMA: &str = "molten.prolly-root.v1";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageRef(String);

impl PageRef {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RootRef(String);

impl RootRef {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticEntry {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}
