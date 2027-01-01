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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeafPage {
    pub schema: String,
    pub profile_ref: super::SpecRef,
    pub entries: Vec<SemanticEntry>,
    pub encoded_len: u32,
    pub node_ref: PageRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildRange {
    pub min_key: Vec<u8>,
    pub max_key: Vec<u8>,
    pub node_ref: PageRef,
    pub encoded_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternalPage {
    pub schema: String,
    pub profile_ref: super::SpecRef,
    pub children: Vec<ChildRange>,
    pub encoded_len: u32,
    pub node_ref: PageRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MerklePage {
    Leaf(LeafPage),
    Internal(InternalPage),
}

impl MerklePage {
    pub fn node_ref(&self) -> &PageRef {
        match self {
            Self::Leaf(node) => &node.node_ref,
            Self::Internal(node) => &node.node_ref,
        }
    }

    pub fn encoded_len(&self) -> u32 {
        match self {
            Self::Leaf(node) => node.encoded_len,
            Self::Internal(node) => node.encoded_len,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedBlock {
    pub node_ref: PageRef,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleRoot {
    pub schema: String,
    pub profile_ref: super::SpecRef,
    pub top_node_ref: PageRef,
    pub height: u16,
    pub entry_count: u32,
    pub root_ref: RootRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexSnapshot {
    pub root: MerkleRoot,
    pub blocks: Vec<EncodedBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexBuild {
    pub snapshot: IndexSnapshot,
    pub logical_bytes: u64,
    pub block_bytes: u64,
}
