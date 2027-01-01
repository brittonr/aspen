#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod bounds;
mod codecs;
mod domains;

pub use bounds::*;
pub use codecs::*;
pub use domains::*;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpecRef(String);

impl SpecRef {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MerkleLimits {
    pub max_key_bytes: u32,
    pub max_value_bytes: u32,
    pub max_entries: u32,
    pub max_tree_height: u16,
    pub max_diff_records: u32,
    pub max_graph_facts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleSpec {
    pub schema: String,
    pub format: String,
    pub format_version: u32,
    pub key_codec: String,
    pub value_codec: String,
    pub comparison: String,
    pub node_codec: String,
    pub boundary_domain: String,
    pub boundary_seed_ref: String,
    pub size_accounting: String,
    pub min_node_bytes: u32,
    pub target_node_bytes: u32,
    pub max_node_bytes: u32,
    pub min_fanout: u16,
    pub target_fanout: u16,
    pub max_fanout: u16,
    pub profile_domain: String,
    pub leaf_domain: String,
    pub internal_domain: String,
    pub root_domain: String,
    pub limits: MerkleLimits,
    pub profile_ref: SpecRef,
}
